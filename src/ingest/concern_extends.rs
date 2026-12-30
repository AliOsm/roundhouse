//! A Concern's class methods reach an includer by `extend ClassMethods`, so a
//! module the class extends later answers ahead of them. A copy of them is the
//! class's own method, ahead of every module it extends. So where an extended
//! module defines one of their names, the class gets the `extend` Rails makes,
//! and no copy. Only the Ruby targets carry an app module's `extend`; the
//! others refuse it, so no target loses a copy it could have run.
//!
//! Not for every class that extends a module: the Ruby emit writes a call that
//! reaches its method by `extend` after the body's assignments, which a call of
//! a copy is not.

use crate::det::{HashMap, HashSet};
use crate::app::IncludeGraph;
use crate::dialect::{LibraryClass, MethodDef, MethodReceiver, Model, ModelBodyItem};
use crate::expr::{Expr, ExprNode};
use crate::ident::{ClassId, Symbol};
use crate::span::Span;

use super::lexical_constants::LexicalConstants;

/// What each module of the app gives a class that extends it.
pub(super) struct AppModules(HashMap<ClassId, HashSet<Symbol>>);

impl AppModules {
    pub(super) fn of(classes: &[LibraryClass]) -> Self {
        let graph = IncludeGraph::new(classes);
        let mut own: HashMap<&ClassId, Vec<&Symbol>> = HashMap::default();
        for module in classes.iter().filter(|c| c.is_module) {
            let methods = module.methods().filter(|m| m.receiver == MethodReceiver::Instance);
            own.entry(&module.name).or_default().extend(methods.map(|m| &m.name));
        }
        let given = own.keys().map(|&name| {
            let ancestors = graph.ancestors(vec![vec![name.clone()]], &HashSet::default());
            (name.clone(), ancestors.iter().filter_map(|a| own.get(a)).flatten().map(|&m| m.clone()).collect())
        });
        Self(given.collect())
    }

    /// Whether a module that `calls`, in the body of `owner`, extend defines the name of one of `methods`.
    pub(super) fn override_any<'a, 'm>(
        &self,
        owner: &ClassId,
        calls: impl Iterator<Item = &'a Expr>,
        mut methods: impl Iterator<Item = &'m MethodDef>,
    ) -> bool {
        let scope: Vec<&str> = owner.0.as_str().split("::").collect();
        // Each name as Ruby looks it up: from the class outward.
        let extended: Vec<&HashSet<Symbol>> = calls
            .flat_map(|call| mixed_in(call, "extend"))
            .filter_map(|written| {
                (0..=scope.len()).rev().find_map(|n| {
                    let path = scope[..n].iter().copied().chain([written.0.as_str()]).collect::<Vec<_>>().join("::");
                    self.0.get(&ClassId(Symbol::from(path)))
                })
            })
            .collect();
        !extended.is_empty() && methods.any(|m| extended.iter().any(|names| names.contains(&m.name)))
    }
}

/// The modules an `include` or `extend` statement names.
pub(super) fn mixed_in<'a>(call: &'a Expr, mixin: &'a str) -> impl Iterator<Item = ClassId> + 'a {
    let args = match &*call.node {
        ExprNode::Send { recv, method, args, .. }
            if method.as_str() == mixin && recv.as_ref().is_none_or(|r| matches!(&*r.node, ExprNode::SelfRef)) =>
        {
            args.as_slice()
        }
        _ => &[],
    };
    args.iter().filter_map(|arg| match &*arg.node {
        ExprNode::Const { path } => Some(crate::analyze::mixin_path_id(path)),
        _ => None,
    })
}

/// Writes `extend concern::ClassMethods` ahead of the `include` that `brings` the Concern.
pub(super) fn extend_in_model(model: &mut Model, concern: &ClassId, brings: impl Fn(&ClassId) -> bool) {
    let include = model.body.iter().enumerate().find_map(|(i, item)| match item {
        ModelBodyItem::Unknown { expr, .. } if mixed_in(expr, "include").any(|m| brings(&m)) => Some((i, expr.span)),
        _ => None,
    });
    let (at, span) = include.unwrap_or((model.body.len(), Span::synthetic()));
    let item = ModelBodyItem::Unknown { expr: extend_call(concern, span), leading_comments: Vec::new(), leading_blank_line: false };
    model.body.insert(at, item);
}

/// [`extend_in_model`], for a plain class.
pub(super) fn extend_in_class(class: &mut LibraryClass, concern: &ClassId, brings: impl Fn(&ClassId) -> bool) {
    let there = |s: &crate::class_body::BodyStatement| s.include().is_some_and(|include| brings(&include.module));
    let span = class.ran.statements().iter().find(|s| there(s)).map_or(Span::synthetic(), |s| s.span());
    class.ran.insert_call_before(extend_call(concern, span), there);
}

/// The module those `extend`s name, which Concern's `class_methods` makes in Rails.
pub(super) fn class_methods_module(concern: &ClassId, methods: &[MethodDef], constants: &LexicalConstants) -> LibraryClass {
    let mut module = LibraryClass::new(module_name(concern));
    module.is_module = true;
    for method in methods {
        let mut method = super::app::concern_class_method_copy(method, constants);
        method.receiver = MethodReceiver::Instance;
        method.enclosing_class = Some(module.name.0.clone());
        module.ran.add_method(method);
    }
    module
}

fn module_name(concern: &ClassId) -> ClassId {
    ClassId(Symbol::from(format!("{}::ClassMethods", concern.0.as_str())))
}

fn extend_call(concern: &ClassId, span: Span) -> Expr {
    let path = module_name(concern).0.as_str().split("::").map(Symbol::from).collect();
    let mut module = Expr::new(span, ExprNode::Const { path });
    module.decisions |= crate::expr::GENERATED_CONST_REF;
    Expr::new(span, ExprNode::Send { recv: None, method: Symbol::from("extend"), args: vec![module], block: None, parenthesized: false })
}
