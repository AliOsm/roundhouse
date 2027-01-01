//! A Concern's class methods reach an includer by `extend ClassMethods`, so a
//! module the class extends later answers ahead of them. A copy of one is the
//! class's own method, ahead of every module it extends. So a name an extended
//! module also defines is not copied: the class gets the `extend` Rails makes,
//! of an `OverriddenClassMethods` holding those names. Only the Ruby targets carry an app
//! module's `extend`; the others refuse it, so no target loses a copy it could
//! have run.
//!
//! Every other name is still copied. Macro expansion reads the copies, and the
//! Ruby emit keeps a call of a copy in its place in the body, where it writes a
//! call that reaches its method by `extend` after the body's assignments.

use crate::app::IncludeGraph;
use crate::det::{HashMap, HashSet};
use crate::dialect::{LibraryClass, MethodDef, MethodReceiver, Model, ModelBodyItem};
use crate::expr::{Expr, ExprNode};
use crate::ident::{ClassId, Symbol};
use crate::span::Span;

use super::lexical_constants::LexicalConstants;

pub(super) struct AppModules {
    /// What each module of the app gives a class that extends it.
    given: HashMap<ClassId, HashSet<Symbol>>,
    /// Each `included do`, and the Concern it is of.
    blocks: Vec<(Span, ClassId)>,
}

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
        let modules: HashSet<&ClassId> = classes.iter().filter(|c| c.is_module).map(|c| &c.name).collect();
        let blocks = modules.into_iter().flat_map(|module| {
            super::included_blocks::block_spans(classes, module, "included").into_iter().map(|span| (span, module.clone()))
        });
        Self { given: given.collect(), blocks: blocks.collect() }
    }

    /// The names of `methods`, each with its Concern, that a module `calls`, in the body of `owner`, extend also defines.
    /// Not one a Concern's `included do` extends, where a Concern that `brings` that one defines the name: ActiveSupport
    /// extends its class methods after that block, so its copy answers first.
    pub(super) fn overridden<'a, 'm>(
        &self,
        owner: &ClassId,
        calls: impl Iterator<Item = &'a Expr>,
        methods: &[(&'m ClassId, &'m MethodDef)],
        brings: impl Fn(&ClassId, &ClassId) -> bool,
    ) -> HashSet<Symbol> {
        let scope: Vec<&str> = owner.0.as_str().split("::").collect();
        let mut overridden = HashSet::default();
        for (call, written) in calls.flat_map(|call| mixed_in(call, "extend").map(move |written| (call, written))) {
            // Each name as Ruby looks it up: from the class outward.
            let names = (0..=scope.len()).rev().find_map(|n| {
                let path = scope[..n].iter().copied().chain([written.0.as_str()]).collect::<Vec<_>>().join("::");
                self.given.get(&ClassId(Symbol::from(path)))
            });
            let Some(names) = names else { continue };
            let from = self.blocks.iter().find(|(block, _)| block.contains(call.span)).map(|(_, concern)| concern);
            let extends_later = |concern: &ClassId| from.is_some_and(|from| from != concern && brings(concern, from));
            let kept: HashSet<&Symbol> = methods.iter().filter(|(concern, _)| extends_later(concern)).map(|(_, m)| &m.name).collect();
            overridden.extend(methods.iter().map(|(_, m)| &m.name).filter(|name| names.contains(*name) && !kept.contains(name)).cloned());
        }
        overridden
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

/// The modules made of each Concern's class methods: one for each set of names an includer has overridden. Not one for
/// all: an includer that copies a name would find it there again by `super`.
#[derive(Default)]
pub(super) struct OverriddenModules(HashMap<ClassId, Vec<HashSet<Symbol>>>);

impl OverriddenModules {
    /// The module that holds `names` of `concern`.
    pub(super) fn module(&mut self, concern: &ClassId, names: HashSet<Symbol>) -> ClassId {
        let sets = self.0.entry(concern.clone()).or_default();
        let index = sets.iter().position(|set| *set == names).unwrap_or_else(|| {
            sets.push(names);
            sets.len() - 1
        });
        module_name(concern, index)
    }

    /// Each Concern, with the name of a module made of it and the methods that one holds.
    pub(super) fn into_modules(self) -> impl Iterator<Item = (ClassId, ClassId, HashSet<Symbol>)> {
        self.0.into_iter().flat_map(|(concern, sets)| {
            sets.into_iter().enumerate().map(move |(index, names)| (concern.clone(), module_name(&concern, index), names))
        })
    }
}

/// Writes `extend module` ahead of the `include` that `brings` its Concern.
pub(super) fn extend_in_model(model: &mut Model, module: &ClassId, brings: impl Fn(&ClassId) -> bool) {
    let include = model.body.iter().enumerate().find_map(|(i, item)| match item {
        ModelBodyItem::Unknown { expr, .. } if mixed_in(expr, "include").any(|m| brings(&m)) => Some((i, expr.span)),
        _ => None,
    });
    let (at, span) = include.unwrap_or((model.body.len(), Span::synthetic()));
    let item = ModelBodyItem::Unknown { expr: extend_call(module, span), leading_comments: Vec::new(), leading_blank_line: false };
    model.body.insert(at, item);
}

/// [`extend_in_model`], for a plain class.
pub(super) fn extend_in_class(class: &mut LibraryClass, module: &ClassId, brings: impl Fn(&ClassId) -> bool) {
    let there = |s: &crate::class_body::BodyStatement| s.include().is_some_and(|include| brings(&include.module));
    let span = class.ran.statements().iter().find(|s| there(s)).map_or(Span::synthetic(), |s| s.span());
    class.ran.insert_call_before(extend_call(module, span), there);
}

/// The module those `extend`s name. Not `ClassMethods`, which in Rails holds all of the Concern's.
pub(super) fn overridden_module<'a>(
    name: ClassId,
    methods: impl Iterator<Item = &'a MethodDef>,
    constants: &LexicalConstants,
) -> LibraryClass {
    let mut module = LibraryClass::new(name);
    module.is_module = true;
    for method in methods {
        let mut method = super::app::concern_class_method_copy(method, constants);
        method.receiver = MethodReceiver::Instance;
        method.enclosing_class = Some(module.name.0.clone());
        module.ran.add_method(method);
    }
    module
}

fn module_name(concern: &ClassId, index: usize) -> ClassId {
    let number = if index == 0 { String::new() } else { (index + 1).to_string() };
    ClassId(Symbol::from(format!("{}::OverriddenClassMethods{number}", concern.0.as_str())))
}

fn extend_call(module: &ClassId, span: Span) -> Expr {
    // Not from the class outward: a constant of its own may have the Concern's name.
    let path = std::iter::once(Symbol::from("")).chain(module.0.as_str().split("::").map(Symbol::from)).collect();
    let mut module = Expr::new(span, ExprNode::Const { path });
    module.decisions |= crate::expr::GENERATED_CONST_REF;
    Expr::new(span, ExprNode::Send { recv: None, method: Symbol::from("extend"), args: vec![module], block: None, parenthesized: false })
}
