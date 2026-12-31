//! Opt-in preparation of analyzed application code for a typed library.
//! Keep the original tree available for diagnostics and other providers.
use super::{Form, OWNER, RelationApi, relation_ty};
use crate::{
    App, ClassId, Symbol, Ty,
    dialect::{MethodDef, MethodReceiver, Model, Scope},
    expr::{ArrayStyle, Expr, ExprNode as N},
    lower::typing::with_ty,
};
use std::sync::Arc;

impl RelationApi {
    /// Bind a complete method or return the first unsupported Relation send.
    /// This is a type and call-shape check. A provider must still check its
    /// available methods, column types and supported argument values.
    pub fn lower_method(
        &self,
        app: &App,
        owner: &ClassId,
        source: &MethodDef,
    ) -> Result<MethodDef, Symbol> {
        let mut method = source.clone();
        let root = match source.receiver {
            MethodReceiver::Class => app.models.iter().find(|m| m.name == *owner),
            MethodReceiver::Instance => None,
        };
        Flow { api: self, app, root }.visit(&mut method.body)?;
        if let Some(sig) = &mut method.signature {
            materialize(sig);
        }
        Ok(method)
    }

    /// Prepare a controller action without treating implicit sends such as
    /// params as model forwards. Keep rendering and request lowering separate.
    pub fn lower_action(&self, app: &App, source: &Expr) -> Result<Expr, Symbol> {
        let mut body = source.clone();
        Flow { api: self, app, root: None }.visit(&mut body)?;
        Ok(body)
    }

    /// Keep a named scope as a call so its receiver and arguments run once.
    pub fn lower_scope(&self, app: &App, model: &Model, source: &Scope) -> Result<Scope, Symbol> {
        let mut scope = source.clone();
        Flow { api: self, app, root: Some(model) }.visit(&mut scope.body)?;
        Ok(scope)
    }
}

// Replace only the analyzer's abstract relation leaves. In particular,
// keep the nil arm of a conditional return and the shape of signatures.
fn materialize(ty: &mut Ty) {
    if ty.find_type(&|t| matches!(t, Ty::Relation { .. })).is_none() {
        return;
    }
    match ty {
        Ty::Relation { of } => *ty = relation_ty(of),
        Ty::Array { elem } => materialize(Arc::make_mut(elem)),
        Ty::Hash { key, value } => {
            materialize(Arc::make_mut(key));
            materialize(Arc::make_mut(value));
        }
        Ty::Class { args, .. } | Ty::Tuple { elems: args } | Ty::Union { variants: args } => {
            args.iter_mut().for_each(materialize);
        }
        Ty::Record { row } => row.fields.values_mut().for_each(materialize),
        Ty::Fn(sig) => {
            for p in sig.params.iter_mut() {
                materialize(Arc::make_mut(&mut p.ty));
            }
            if let Some(block) = &mut sig.block {
                materialize(Arc::make_mut(block));
            }
            materialize(Arc::make_mut(&mut sig.ret));
        }
        _ => {}
    }
}

struct Flow<'a> {
    api: &'a RelationApi,
    app: &'a App,
    root: Option<&'a Model>,
}

fn app_method(model: &Model, name: &Symbol) -> bool {
    model.scopes().any(|s| s.name == *name)
        || model.methods().any(|m| m.receiver == MethodReceiver::Class && m.name == *name)
}

// Binding runs before the children so dotted markers are still visible.
// A sequence can carry its result type on just the final expression.
fn result_type(e: &Expr) -> Option<&Ty> {
    match (&e.ty, &*e.node) {
        (None, N::Seq { exprs }) => result_type(exprs.last()?),
        _ => e.ty.as_ref(),
    }
}

fn row_type(ty: &Ty) -> Option<&ClassId> {
    match ty {
        Ty::Relation { of } => Some(of),
        Ty::Class { id, args } if id.0.as_str() == OWNER => match args.as_slice() {
            [Ty::Class { id, .. }] => Some(id),
            _ => None,
        },
        _ => None,
    }
}

impl Flow<'_> {
    fn query(&self, method: &Symbol, ty: Option<&Ty>) -> bool {
        ty.and_then(row_type).is_some()
            || self.api.0.iter().any(|entry| entry.message == *method)
            || crate::catalog::is_relation_builder_name(method.as_str())
    }

    fn qualify(&self, e: &mut Expr) {
        let Some(model) = self.root else { return };
        let N::Send { recv, method, .. } = &mut *e.node else { return };
        if recv.as_ref().is_none_or(|r| matches!(&*r.node, N::SelfRef))
            && self.query(method, e.ty.as_ref())
            && !app_method(model, method)
        {
            *recv = Some(with_ty(
                Expr::new(e.span, N::Const { path: model.name.const_path() }),
                Ty::Class { id: model.name.clone(), args: Default::default() },
            ));
        }
    }

    fn visit(&self, e: &mut Expr) -> Result<(), Symbol> {
        self.qualify(e);
        // Consume a dotted marker before descending into the receiver.
        // An empty where on its own does not return a usable Relation.
        if let N::Send { recv: Some(recv), method, .. } = &mut *e.node {
            if self.api.0.iter().any(|entry| entry.message == *method && entry.marker.is_some()) {
                self.qualify(recv);
            }
            self.send(e)?;
        }
        let mut result = Ok(());
        e.node.for_each_child_mut(&mut |child| {
            if result.is_ok() {
                result = self.visit(child);
            }
        });
        result?;
        if let Some(ty) = &mut e.ty {
            materialize(ty);
        } else if let N::Seq { exprs } = &*e.node {
            e.ty = exprs.last().and_then(|last| last.ty.clone());
        }
        Ok(())
    }

    fn forward(&self, recv: &Expr, name: &Symbol) -> Option<&Model> {
        let N::Const { path } = &*recv.node else { return None };
        self.app.models.iter().find(|m| m.name.const_path() == *path && !app_method(m, name))
    }

    fn send(&self, e: &mut Expr) -> Result<(), Symbol> {
        let N::Send { recv: Some(recv), method, .. } = &*e.node else { return Ok(()) };
        let model = if let Some(id) = result_type(recv).and_then(row_type) {
            id
        } else if matches!(result_type(recv), Some(Ty::Union { variants }) if variants.iter().any(|v| row_type(v).is_some()))
        {
            return Err(method.clone());
        } else if let Some(model) = self.forward(recv, method)
            && self.query(method, e.ty.as_ref())
        {
            // The public Relation API also includes instance-only calls
            // such as to_a. Rails decides which ones a model forwards.
            if crate::catalog::lookup(method.as_str(), crate::catalog::ReceiverContext::Class)
                .is_none()
            {
                return Err(method.clone());
            }
            &model.name
        } else {
            return Ok(());
        };
        let call = self.api.bind(e, model).ok_or_else(|| method.clone())?;
        // Never consume an application-defined "where" that returns a
        // Relation, or an unrelated helper with the same spelling.
        if let Some(marker) = call.marker {
            let base = call.receiver;
            if result_type(base).and_then(row_type) != Some(model)
                && self.forward(base, marker).map(|m| &m.name) != Some(model)
            {
                return Err(marker.clone());
            }
        }
        let dotted = call.marker.is_some();
        let (name, form, result) = (call.name.clone(), call.form, call.result);
        let N::Send { recv, method, args, .. } = &mut *e.node else { unreachable!() };
        if dotted {
            let N::Send { recv: base, .. } = &mut *recv.as_mut().unwrap().node else {
                unreachable!()
            };
            *recv = base.take();
        }
        *method = name;
        if form == Form::Bound {
            let elements = args.split_off(1);
            args.push(with_ty(
                Expr::new(e.span, N::Array { elements, style: ArrayStyle::Brackets }),
                Ty::Array { elem: Ty::Int.into() },
            ));
        }
        e.ty = Some(result);
        Ok(())
    }
}
