//! `helper_method :params` names what a view asks the controller for anyway (`ActionView::Helpers::ControllerHelper`).
//! Kept as a method of the app's own, it hid the request's parameters behind one no pass knows.

use crate::app::App;
use crate::dialect::ControllerBodyItem;
use crate::expr::{Expr, ExprNode, Literal};

// Not `headers`, `response` or `request_forgery_protection_token`: a view reaches those by the declaration alone.
const DELEGATED: &[&str] = &["params", "session", "cookies", "flash", "request", "action_name", "controller_name", "controller_path"];

pub(super) fn drop_declared(app: &mut App) {
    for name in DELEGATED {
        // Not any class's: a plain one with a `params` of its own is no controller's.
        let defined = app.library_classes.iter().any(|lc| lc.is_module && lc.methods().any(|m| m.name.as_str() == *name))
            || app.controllers.iter().flat_map(|c| &c.body).any(|item| match item {
                ControllerBodyItem::Action { action, .. } => action.name.as_str() == *name,
                ControllerBodyItem::Unknown { expr, .. } => reads(expr, name),
                _ => false,
            });
        if !defined {
            let name = crate::ident::Symbol::from(*name);
            app.view_visible_controller_methods.remove(&name);
            app.helper_method_declarers.remove(&name);
        }
    }
}

/// `attr_reader :request`, or `attr_accessor`.
fn reads(e: &Expr, name: &str) -> bool {
    matches!(&*e.node, ExprNode::Send { recv: None, method, args, .. } if matches!(method.as_str(), "attr_reader" | "attr_accessor" | "attr")
        && args.iter().any(|arg| match &*arg.node {
            ExprNode::Lit { value: Literal::Sym { value } } => value.as_str() == name,
            ExprNode::Lit { value: Literal::Str { value } } => value == name,
            _ => false,
        }))
}
