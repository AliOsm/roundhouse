//! Options of `render` and `render_to_string` nothing here reads. Each is an error where it is written: dropped, `variants:`
//! renders another template than Rails does, and the rest raise when the action runs.

use crate::app::App;
use crate::diagnostic::Diagnostic;
use crate::dialect::ControllerBodyItem;
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::Symbol;

pub(super) fn report(app: &App) {
    for controller in &app.controllers {
        for item in &controller.body {
            if let ControllerBodyItem::Action { action, .. } = item {
                walk(&action.body);
            }
        }
    }
    for view in &app.views {
        walk(&view.body);
    }
}

fn walk(e: &Expr) {
    e.node.for_each_child(&mut |c| walk(c));
    let ExprNode::Send { recv: None, method, args, .. } = &*e.node else { return };
    let to_string = method.as_str() == "render_to_string";
    if !to_string && method.as_str() != "render" {
        return;
    }
    for arg in args {
        let ExprNode::Hash { entries, kwargs: true } = &*arg.node else { continue };
        for (key, _) in entries {
            let ExprNode::Lit { value: Literal::Sym { value } } = &*key.node else { continue };
            let detail = match value.as_str() {
                "variants" => "the template of a named variant is not picked; `request.variant =` before the render is",
                "inline" | "collection" if to_string => "it is rendered by `render` alone",
                _ => continue,
            };
            super::prism::push(Diagnostic::unsupported(e.span, None, Symbol::from(format!("{} {}:", method.as_str(), value.as_str())), detail));
        }
    }
}
