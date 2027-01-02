//! Bind the closed read contract after model lowering. The regular model
//! lowerer treats relation results as arrays. Here the builders stay lazy
//! and only the terminal has the inferred record or array result.
use crate::{
    App, Ty,
    det::HashSet,
    diagnostic::{Diagnostic, DiagnosticKind},
    dialect::{LibraryClass, Model, ModelBodyItem},
    expr::{ArrayStyle, Expr, ExprNode as N, Literal},
    ident::{ClassId, Symbol},
    schema::{ColumnType, Table},
    span::Span,
};

fn dynamic_read(d: &Diagnostic) -> bool {
    matches!(&d.kind, DiagnosticKind::LowerResidue { pass, construct, .. }
        if pass.as_str() == "relation_residue" && construct.as_str() == "dynamic_relation")
}

/// Keep normal SQL lowering and diagnostics for every site the runtime
/// cannot handle. Never generalize a successful binding to a whole model.
pub(crate) struct RelationCalls {
    candidates: HashSet<Span>,
    bound: HashSet<Span>,
}

impl RelationCalls {
    pub(crate) fn new(diagnostics: &[Diagnostic]) -> Self {
        // A concern can copy one call into multiple owners. The residue
        // ledger records a span per copy but no owner. Only bind sites
        // where we can identify the exact diagnostic to retire.
        let mut candidates = HashSet::default();
        let mut shared = HashSet::default();
        for d in diagnostics.iter().filter(|d| dynamic_read(d)) {
            if !candidates.insert(d.span) {
                shared.insert(d.span);
            }
        }
        candidates.retain(|span| !shared.contains(span));
        Self { candidates, bound: HashSet::default() }
    }

    pub(crate) fn retain_unbound(&self, diagnostics: &mut Vec<Diagnostic>) {
        diagnostics.retain(|d| !dynamic_read(d) || !self.bound.contains(&d.span));
    }

    pub(crate) fn bind(&mut self, app: &App, classes: &mut [LibraryClass]) -> Vec<ClassId> {
        let mut models = Vec::new();
        for class in classes {
            let Some(model) = app.models.iter().find(|m| m.name == class.name) else { continue };
            let name = model.name.0.as_str();
            let plain = model
                .parent
                .as_ref()
                .is_some_and(|p| matches!(p.0.as_str(), "ApplicationRecord" | "ActiveRecord::Base"));
            let Some(table) = app.schema.tables.get(&model.table.0) else { continue };
            let keyed = !table.known_keyless
                && table.primary_key_columns.len() <= 1
                && table.columns.iter().any(|c| {
                    c.primary_key
                        && c.name.as_str() == "id"
                        && matches!(c.col_type, ColumnType::Integer | ColumnType::BigInt)
                })
                && !table.columns.iter().any(|c| c.name.as_str() == "type");
            let parent = app.models.iter().find(|m| Some(&m.name) == model.parent.as_ref());
            let is_abstract = super::model_to_library::markers::is_abstract_class;
            if !plain
                || is_abstract(model)
                || parent.is_some_and(|p| {
                    !is_abstract(p)
                        || p.parent.as_ref().is_none_or(|base| base.0.as_str() != "ActiveRecord::Base")
                        || super::default_scope::declarations(p).next().is_some()
                        || p.methods().any(conflicts_with_binding)
                })
                || !keyed
                || name.contains("::")
                || !model.sti_subclass_names.is_empty()
                || model.primary_key.as_ref().is_some_and(|k| k.as_str() != "id")
                || super::default_scope::declarations(model).next().is_some()
                || class.methods().any(conflicts_with_binding)
            {
                continue;
            }
            let flat = plain_columns(model) && parent.is_none_or(plain_columns);
            let mut used = false;
            for method in class.methods_mut() {
                if method.name_span.is_synthetic() {
                    continue;
                }
                let N::Send { recv: Some(rows), method: terminal, args, block: None, .. } =
                    &mut *method.body.node
                else {
                    continue;
                };
                if !matches!(terminal.as_str(), "first" | "to_a")
                    || !args.is_empty()
                    || rows.span.is_synthetic()
                    || !self.candidates.contains(&rows.span)
                {
                    continue;
                }
                // Validate a copy so a rejected suffix or an inconsistent parameter
                // leaves both the original method and the diagnostic unchanged.
                let mut candidate = rows.clone();
                let mut read = Read { model, table, flat, inferred: vec![] };
                if read.bind(&mut candidate).is_some() {
                    if !read.inferred.is_empty() {
                        if method.signature.is_some() {
                            continue;
                        }
                        let Some(ret) = method.body.ty.clone() else { continue };
                        let params = method
                            .params
                            .iter()
                            .map(|p| {
                                if p.keyword || p.rest || p.default.is_some() || p.forwarding {
                                    return None;
                                }
                                read.inferred.iter().find(|(name, _)| name == &p.name).cloned()
                            })
                            .collect::<Option<Vec<_>>>();
                        let Some(params) = params.filter(|p| p.len() == read.inferred.len()) else {
                            continue;
                        };
                        method.signature = Some(super::typing::fn_sig(params, ret));
                    }
                    *rows = candidate;
                    self.bound.insert(rows.span);
                    used = true;
                }
            }
            if used {
                models.push(model.name.clone());
            }
        }
        models
    }
}

fn conflicts_with_binding(method: &crate::dialect::MethodDef) -> bool {
    matches!(method.name.as_str(), "where" | "where_sql" | "where_not" | "_shared_relation")
}

// These declarations can change how a column name or value is interpreted.
fn plain_columns(model: &Model) -> bool {
    model.enums.is_empty() && !model.body.iter().any(|item| matches!(item,
        ModelBodyItem::Unknown { expr, .. } if matches!(&*expr.node, N::Send { method, .. }
            if matches!(method.as_str(), "serialize" | "store" | "encrypts" | "alias_attribute" | "attribute"))))
}

struct Read<'a> {
    model: &'a Model,
    table: &'a Table,
    flat: bool,
    inferred: Vec<(Symbol, Ty)>,
}

impl Read<'_> {
    fn bind(&mut self, e: &mut Expr) -> Option<()> {
        let N::Send { recv: Some(recv), method, args, block: None, .. } = &mut *e.node else { return None };
        match (method.as_str(), args.as_mut_slice()) {
            ("where" | "not", [condition]) if matches!(&*condition.node, N::Hash { .. }) => {
                self.conditions(condition)?;
                if method.as_str() == "not" {
                    // Only the empty, blockless where in where.not is a marker.
                    let N::Send { recv: Some(base), method: marker, args, block: None, .. } = &*recv.node
                    else {
                        return None;
                    };
                    if marker.as_str() != "where" || !args.is_empty() {
                        return None;
                    }
                    *recv = base.clone();
                    *method = "where_not".into();
                }
            }
            ("where", [condition, binds @ ..]) => {
                let N::Lit { value: Literal::Str { value } } = &*condition.node else { return None };
                if (!value.is_empty() && value.trim().is_empty())
                    || value.matches('?').count() != binds.len()
                    || binds.iter().any(|arg| arg.ty != Some(Ty::Int))
                {
                    return None;
                }
                *method = "where_sql".into();
                let elements = args.split_off(1);
                args.push(super::typing::with_ty(
                    Expr::new(e.span, N::Array { elements, style: ArrayStyle::Brackets }),
                    Ty::Array { elem: Ty::Int.into() },
                ));
            }
            _ => return None,
        }
        if !matches!(&*recv.node, N::Const { path } if *path == self.model.name.const_path()) {
            self.bind(recv)?;
        }
        let row = Ty::Class { id: self.model.name.clone(), args: vec![].into() };
        e.ty =
            Some(Ty::Class { id: ClassId(Symbol::from("ActiveRecord::Relation")), args: vec![row].into() });
        Some(())
    }

    fn conditions(&mut self, condition: &mut Expr) -> Option<()> {
        let N::Hash { entries, .. } = &mut *condition.node else { return None };
        if !self.flat || entries.is_empty() {
            return None;
        }
        let mut seen = HashSet::default();
        for (key, value) in entries {
            let name = match &*key.node {
                N::Lit { value: Literal::Sym { value } } => value.as_str(),
                N::Lit { value: Literal::Str { value } } => value.as_str(),
                _ => return None,
            };
            if !seen.insert(name)
                || name.contains('.')
                || self.model.associations().any(|a| a.name().as_str() == name)
            {
                return None;
            }
            let col = self.table.columns.iter().find(|c| c.name.as_str() == name)?;
            if col.array || col.in_database.is_some() || col.integer_limit.is_some() {
                return None;
            }
            let ty = match col.col_type {
                ColumnType::Integer | ColumnType::BigInt => Ty::Int,
                ColumnType::Boolean => Ty::Bool,
                ColumnType::String { .. } | ColumnType::Text => Ty::Str,
                _ => return None,
            };
            match &*value.node {
                N::Lit { value: Literal::Nil } => (),
                N::Lit { .. } | N::Var { .. } if value.ty.as_ref() == Some(&ty) => (),
                N::Var { name, .. } if matches!(value.ty, Some(Ty::Var { .. })) => {
                    if let Some((_, prior)) = self.inferred.iter().find(|(n, _)| n == name) {
                        if *prior != ty {
                            return None;
                        }
                    } else {
                        self.inferred.push((name.clone(), ty.clone()));
                    }
                    value.ty = Some(ty);
                }
                _ => return None,
            }
        }
        Some(())
    }
}
