//! What an `app/helpers` module answers with: its own methods and those of the modules it includes and prepends.

use super::helper_method_scope::included_names;
use crate::App;
use crate::dialect::LibraryClass;
use crate::expr::{Expr, ExprNode};
use crate::ident::{ClassId, Symbol};

/// Enters the methods of a helper module and of what it mixes in, each after those Ruby finds it ahead of.
pub(super) fn index_methods(app: &mut App, helper: &LibraryClass) {
    fn supers(e: &Expr) -> bool {
        let mut found = matches!(&*e.node, ExprNode::Super { .. });
        e.node.for_each_child(&mut |c| found = found || supers(c));
        found
    }
    fn walk(classes: &[LibraryClass], lc: &LibraryClass, seen: &mut Vec<ClassId>, out: &mut Vec<(Symbol, ClassId)>) {
        if seen.contains(&lc.name) {
            return;
        }
        seen.push(lc.name.clone());
        let mixed = mixed_in(classes, lc);
        let mut enter = |before: bool, out: &mut Vec<(Symbol, ClassId)>| {
            for (module, _) in mixed.iter().filter(|(_, prepended)| *prepended == before) {
                if let Some(target) = classes.iter().find(|c| c.name == *module) {
                    // Not a prepended method that goes on to the helper's own: a module function has no `super`.
                    let at = out.len();
                    walk(classes, target, seen, out);
                    let entered = out.split_off(at);
                    out.extend(entered.into_iter().filter(|(name, _)| !before || !target.methods.iter().any(|m| m.name == *name && supers(&m.body))));
                }
            }
        };
        enter(false, out);
        out.extend(lc.methods.iter().map(|m| (m.name.clone(), lc.name.clone())));
        enter(true, out);
    }
    let mut found = Vec::new();
    walk(&app.library_classes, helper, &mut Vec::new(), &mut found);
    app.helper_method_index.extend(found);
}

/// The app's modules `lc` includes (`false`) and prepends (`true`), in the order written.
pub(super) fn mixed_in(classes: &[LibraryClass], lc: &LibraryClass) -> Vec<(ClassId, bool)> {
    let resolve = |id: &ClassId| resolve(classes, &lc.name, id);
    let included = lc.includes.iter().filter_map(|id| Some((resolve(id)?, false)));
    let prepended = lc.calls().filter(|e| is_mixin(e, "prepend")).flat_map(included_names);
    included.chain(prepended.filter_map(|id| Some((resolve(&id)?, true)))).collect()
}

pub(crate) fn is_mixin(e: &Expr, word: &str) -> bool {
    matches!(&*e.node, ExprNode::Send { recv, method, .. }
        if method.as_str() == word && recv.as_ref().is_none_or(|r| matches!(&*r.node, ExprNode::SelfRef)))
}

pub(crate) fn resolve(classes: &[LibraryClass], owner: &ClassId, written: &ClassId) -> Option<ClassId> {
    let name = written.0.as_str();
    let mut scope = (!name.starts_with("::")).then(|| owner.0.as_str());
    let name = name.trim_start_matches("::");
    loop {
        let candidate = scope.map_or_else(|| name.to_string(), |s| format!("{s}::{name}"));
        if let Some(lc) = classes.iter().find(|lc| lc.name.0.as_str() == candidate) {
            return Some(lc.name.clone());
        }
        scope = scope?.rsplit_once("::").map(|(outer, _)| outer);
    }
}
