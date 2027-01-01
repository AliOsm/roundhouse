//! Only the Ruby family's runtime has `ActionDispatch::ContentSecurityPolicy`. Elsewhere the header write named a class
//! that is not there, so every page of an app with a policy answered 500 (TypeScript) or did not compile (Crystal).

use crate::app::App;
use crate::build_target::BuildTarget;
use crate::diagnostic::Diagnostic;
use crate::dialect::ControllerBodyItem;
use crate::expr::{Expr, ExprNode, LValue, Literal};

fn is_pure_disable_or_noop_csp_body(body: &Expr) -> bool {
    match &*body.node {
        ExprNode::Lit { value: Literal::Nil } => true,
        ExprNode::Seq { exprs } => match exprs.as_slice() {
            [assign, tail] => {
                matches!(&*tail.node, ExprNode::Lit { value: Literal::Nil })
                    && matches!(
                        &*assign.node,
                        ExprNode::Assign {
                            target: LValue::Attr { recv, name },
                            value,
                        } if name.as_str() == "content_security_policy"
                            && matches!(
                                &*recv.node,
                                ExprNode::Send { recv: None, method, args, block: None, .. }
                                    if method.as_str() == "request" && args.is_empty()
                            )
                            && matches!(&*value.node, ExprNode::Lit { value: Literal::Nil })
                    )
            }
            _ => false,
        },
        _ => false,
    }
}

pub(super) fn apply(app: &mut App, target: BuildTarget) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if matches!(target, BuildTarget::Ruby | BuildTarget::Jruby | BuildTarget::Spinel | BuildTarget::Roda | BuildTarget::Futamura) || !app.controllers.iter().any(|c| c.csp_header) {
        return diags;
    }
    let app_policy = app
        .rails_application
        .as_ref()
        .and_then(|lc| lc.methods().find(|m| m.name.as_str() == "content_security_policy"));
    let has_block_method = app.controllers.iter().any(|controller| {
        controller.body.iter().any(|item| {
            let ControllerBodyItem::Action { action, .. } = item else { return false };
            action
                .name
                .as_str()
                .strip_prefix("content_security_policy_")
                .is_some_and(|index| index.parse::<usize>().is_ok())
                && !is_pure_disable_or_noop_csp_body(&action.body)
        })
    });
    if app_policy.is_none() && !has_block_method {
        for controller in &mut app.controllers {
            controller.csp_header = false;
            for item in &mut controller.body {
                let ControllerBodyItem::Action { action, .. } = item else { continue };
                let Some(index) = action.name.as_str().strip_prefix("content_security_policy_") else { continue };
                if index.parse::<usize>().is_ok() {
                    action.body = Expr::new(action.body.span, ExprNode::Seq { exprs: Vec::new() });
                }
            }
        }
        return diags;
    }
    // Not dropped in silence: the responses would be less restricted than the app says.
    let mut refuse = |span, whose: String| {
        diags.push(Diagnostic::unsupported(
            span,
            Some(crate::ident::Symbol::from(target.as_str())),
            "content_security_policy",
            format!("{whose} policy: only the ruby family writes the Content-Security-Policy header"),
        ));
    };
    if let Some(policy) = app_policy {
        refuse(policy.body.span, "the app's".to_string());
    }
    for controller in &mut app.controllers {
        controller.csp_header = false;
        let name = controller.name.0.as_str().to_string();
        for item in &mut controller.body {
            let ControllerBodyItem::Action { action, .. } = item else { continue };
            // `ingest::controller_csp` names these.
            let Some(index) = action.name.as_str().strip_prefix("content_security_policy_") else { continue };
            if index.parse::<usize>().is_ok() {
                if app_policy.is_some() || !is_pure_disable_or_noop_csp_body(&action.body) {
                    refuse(action.body.span, format!("`{name}`'s"));
                }
                action.body = Expr::new(action.body.span, ExprNode::Seq { exprs: Vec::new() });
            }
        }
    }
    diags
}
