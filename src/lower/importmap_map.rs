//! An `Importmap::Map` the app builds itself. Its `draw` evaluates the block on the map; here the block takes the map, and its bare
//! `pin`, `pin_all_from` and `enable_integrity!` are called on it, which Spinel can compile.

use crate::App;
use crate::build_target::BuildTarget;
use crate::diagnostic::Diagnostic;
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::{Symbol, VarId};

const MAP: &str = "importmap__";

pub fn apply(app: &mut App, target: BuildTarget) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if !matches!(target, BuildTarget::Ruby | BuildTarget::Jruby | BuildTarget::Spinel) {
        return diags;
    }
    let mut rewrite = |body: &mut Expr| {
        if builds(body) {
            take_block(body);
            if target == BuildTarget::Spinel {
                drop_resolver(body, &mut diags);
            }
        }
    };
    super::for_each_hook_body(app, &mut rewrite);
    // A test's setup builds the map its tests read.
    for tm in &mut app.test_modules {
        let builds = tm.setup.iter().chain(tm.tests.iter().map(|t| &t.body)).chain(tm.helpers.iter().map(|h| &h.body)).any(builds);
        if !builds {
            continue;
        }
        for body in tm.setup.iter_mut().chain(tm.tests.iter_mut().map(|t| &mut t.body)).chain(tm.helpers.iter_mut().map(|h| &mut h.body)) {
            take_block(body);
            if target == BuildTarget::Spinel {
                drop_resolver(body, &mut diags);
            }
        }
    }
    diags
}

/// `Importmap::Map.new` somewhere in `e`.
fn builds(e: &Expr) -> bool {
    let mut found = matches!(&*e.node, ExprNode::Send { recv: Some(r), method, .. }
        if method.as_str() == "new" && matches!(&*r.node, ExprNode::Const { path } if path.iter().map(|s| s.as_str()).filter(|s| !s.is_empty()).eq(["Importmap", "Map"])));
    e.node.for_each_child(&mut |c| found = found || builds(c));
    found
}

fn take_block(e: &mut Expr) {
    e.node.for_each_child_mut(&mut take_block);
    let ExprNode::Send { recv: Some(_), method, args, block: Some(block), .. } = &mut *e.node else { return };
    if method.as_str() != "draw" || !args.is_empty() {
        return;
    }
    let ExprNode::Lambda { params, body, .. } = &mut *block.node else { return };
    match params.as_slice() {
        [] if call_on_map(body, MAP) => params.push(Symbol::from(MAP)),
        // `instance_eval` hands the block the map too.
        [given] => {
            let given = given.to_string();
            call_on_map(body, &given);
        }
        _ => {}
    }
}

fn call_on_map(e: &mut Expr, map: &str) -> bool {
    let mut found = false;
    e.node.for_each_child_mut(&mut |c| found |= call_on_map(c, map));
    let span = e.span;
    if let ExprNode::Send { recv, method, .. } = &mut *e.node
        && recv.as_ref().is_none_or(|r| matches!(&*r.node, ExprNode::SelfRef))
        && matches!(method.as_str(), "pin" | "pin_all_from" | "enable_integrity!")
    {
        *recv = Some(Expr::new(span, ExprNode::Var { id: VarId(0), name: Symbol::from(map) }));
        found = true;
    }
    found
}

/// `resolver: ApplicationController.helpers` as `resolver: nil`: Spinel has no object for the view helpers, which the map calls itself.
fn drop_resolver(e: &mut Expr, diags: &mut Vec<Diagnostic>) {
    e.node.for_each_child_mut(&mut |c| drop_resolver(c, diags));
    let ExprNode::Send { recv: Some(recv), method, args, .. } = &mut *e.node else { return };
    // Not a class's own `digest(resolver: …)`.
    if matches!(&*recv.node, ExprNode::Const { .. }) || !matches!(method.as_str(), "to_json" | "digest" | "preloaded_module_paths" | "preloaded_module_packages") {
        return;
    }
    let Some(ExprNode::Hash { entries, .. }) = args.last_mut().map(|a| &mut *a.node) else { return };
    for (key, value) in entries {
        if !matches!(&*key.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "resolver") {
            continue;
        }
        if matches!(&*value.node, ExprNode::Send { method, args, .. } if matches!(method.as_str(), "helpers" | "view_context" | "view") && args.is_empty()) {
            *value.node = ExprNode::Lit { value: Literal::Nil };
        } else {
            diags.push(Diagnostic::unsupported(value.span, None, "Importmap::Map", "a `resolver:` other than the view helpers".to_string()));
        }
    }
}
