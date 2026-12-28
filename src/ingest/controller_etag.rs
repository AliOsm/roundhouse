//! `etag { current_user&.id }` in a controller: each block's value goes into the ETag of `fresh_when` and `stale?`
//! (actionpack 8.1.4, `ConditionalGet::ClassMethods#etag`). A 304 that left one out would show one user another's page.
//! Rails keeps the blocks in a `class_attribute` a subclass adds to, so they become methods the runtime asks:
//!
//! ```ruby
//! def _etaggers
//!   super + [__etagger_0]
//! end
//! ```
//!
//! A block that takes the options stays as written, for `report_unrecognized_controller_macros`.

use crate::app::App;
use crate::dialect::ControllerBodyItem;
use crate::expr::{Expr, ExprNode};

pub(super) fn expand(app: &mut App) {
    for controller in &mut app.controllers {
        let blocks: Vec<Expr> = controller.body.iter().filter_map(etagger).cloned().collect();
        if blocks.is_empty() {
            continue;
        }
        // Not the names alone of the class above: a private method of its own by that name would run in place of the parent's.
        let own = crate::naming::underscore(controller.name.0.as_str()).replace('/', "_");
        let mut src = String::new();
        for (i, body) in blocks.iter().enumerate() {
            src.push_str(&format!("  def __etagger_{own}_{i}\n{}\n  end\n\n", crate::emit::ruby::expr::emit_expr(body)));
        }
        let calls: Vec<String> = (0..blocks.len()).map(|i| format!("__etagger_{own}_{i}")).collect();
        src.push_str(&format!("  def _etaggers\n    super + [{}]\n  end\n", calls.join(", ")));
        if super::controller_macro_synth::append_private_actions(controller, "<etag>", &src) {
            controller.body.retain(|item| etagger(item).is_none());
        }
    }
}

fn etagger(item: &ControllerBodyItem) -> Option<&Expr> {
    let ControllerBodyItem::Unknown { expr, .. } = item else { return None };
    let ExprNode::Send { recv: None, method, args, block: Some(block), .. } = &*expr.node else { return None };
    if method.as_str() != "etag" || !args.is_empty() {
        return None;
    }
    match &*block.node {
        ExprNode::Lambda { params, extra_params, rest_param: None, body, .. } if params.is_empty() && extra_params.is_empty() => Some(body),
        _ => None,
    }
}
