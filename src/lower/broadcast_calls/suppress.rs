//! `Post.suppressing_turbo_broadcasts { … }`: turbo-rails keeps the switch per class, so it stops the broadcasts of `Post`'s own
//! records and no other's. Only the classes an app names so are asked before a broadcast is sent; for an app that names
//! none, nothing is written.

use crate::app::App;
use crate::dialect::{ControllerBodyItem, MethodReceiver, ModelBodyItem};
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::{ClassId, Symbol};
use crate::build_target::BuildTarget;
use crate::span::Span;
use crate::ty::Ty;

const SWITCH: &str = "suppressing_turbo_broadcasts";
const ASKED: [&str; 2] = ["suppressed_turbo_broadcasts?", "suppressing_turbo_broadcasts?"];

pub(super) fn names(method: &str) -> bool {
    method == SWITCH || method == ASKED[0]
}

pub(super) fn apply(app: &mut App, target: BuildTarget) {
    let models: Vec<ClassId> = app.models.iter().map(|m| m.name.clone()).collect();
    let mut named: Vec<ClassId> = Vec::new();
    // Spinel has no `Turbo::Broadcastable` to answer either name.
    let written_out = target == BuildTarget::Spinel;
    each_body(app, &mut |body, owner| visit(body, owner, &models, written_out, &mut named));
    if named.is_empty() {
        return;
    }
    named.sort();
    named.dedup();
    for model in &mut app.models {
        model.suppressed_broadcasts = named.clone();
        if !named.contains(&model.name) {
            continue;
        }
        let asked = asks(&model.name, !model.sti_subclass_names.is_empty(), None, Span::synthetic());
        for item in &mut model.body {
            if let ModelBodyItem::Unknown { expr, .. } = item {
                refreshes(expr, &asked);
            }
        }
    }
}

/// `call`, sent unless the class of `record` (the record itself where `None`) is being kept quiet.
pub(crate) fn unless_suppressed(call: Expr, class: &ClassId, named: &[ClassId], by_type: bool, record: Option<&Expr>) -> Expr {
    // Not the class alone for a model whose rows are its subclasses': each of those has a switch of its own.
    if !(named.contains(class) || by_type && !named.is_empty()) {
        return call;
    }
    let span = call.span;
    let nil = Expr::new(span, ExprNode::Lit { value: Literal::Nil });
    let mut out = Expr::new(span, ExprNode::If { cond: asks(class, by_type, record, span), then_branch: nil, else_branch: call });
    out.ty = Some(Ty::Nil);
    out
}

fn asks(class: &ClassId, by_type: bool, record: Option<&Expr>, span: Span) -> Expr {
    let name = if by_type {
        let record = record.cloned().unwrap_or_else(|| Expr::new(span, ExprNode::SelfRef));
        send(send(record, "class", Vec::new(), span), "name", Vec::new(), span)
    } else {
        text(class, span)
    };
    let mut asked = send(broadcastable(span), "suppressed?", vec![name], span);
    asked.ty = Some(Ty::Bool);
    asked
}

fn text(class: &ClassId, span: Span) -> Expr {
    let mut e = Expr::new(span, ExprNode::Lit { value: Literal::Str { value: class.0.as_str().to_string() } });
    e.ty = Some(Ty::Str);
    e
}

fn broadcastable(span: Span) -> Expr {
    Expr::new(span, ExprNode::Const { path: vec![Symbol::from("Turbo"), Symbol::from("Broadcastable")] })
}

fn send(recv: Expr, method: &str, args: Vec<Expr>, span: Span) -> Expr {
    let parenthesized = !args.is_empty();
    Expr::new(span, ExprNode::Send { recv: Some(recv), method: Symbol::from(method), args, block: None, parenthesized })
}

/// `owner`: the model whose class side the body runs on.
fn visit(e: &mut Expr, owner: Option<&ClassId>, models: &[ClassId], written_out: bool, named: &mut Vec<ClassId>) {
    e.node.for_each_child_mut(&mut |c| visit(c, owner, models, written_out, named));
    let span = e.span;
    let ExprNode::Send { recv, method, args, block, .. } = &mut *e.node else { return };
    let switch = method.as_str() == SWITCH && block.is_some();
    if !args.is_empty() || !(switch || ASKED.contains(&method.as_str())) {
        return;
    }
    let class = match recv {
        Some(r) => match &*r.node {
            ExprNode::Const { path } => {
                let name = path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("::");
                models.iter().find(|m| m.0.as_str() == name.trim_start_matches("::")).cloned()
            }
            ExprNode::SelfRef => owner.cloned(),
            _ => None,
        },
        None => owner.cloned(),
    };
    // A class held in a variable: which one is known only as it runs, so any may be kept quiet.
    let name = match (&class, &*recv) {
        (Some(class), _) => text(class, span),
        (None, Some(r)) if matches!(&*r.node, ExprNode::Var { .. } | ExprNode::Ivar { .. }) || switch => send(r.clone(), "name", Vec::new(), span),
        _ => return,
    };
    if switch {
        match class {
            Some(class) => named.push(class),
            None => named.extend(models.iter().cloned()),
        }
    }
    if written_out {
        *recv = Some(broadcastable(span));
        *args = vec![name];
        *method = Symbol::from(if switch { "suppressing" } else { "suppressed?" });
    }
}

/// The question `broadcasts_refreshes`' callbacks ask of the base class.
fn refreshes(e: &mut Expr, asked: &Expr) {
    e.node.for_each_child_mut(&mut |c| refreshes(c, asked));
    let base = matches!(&*e.node, ExprNode::Send { recv: Some(r), method, .. }
        if method.as_str() == "suppressing_turbo_broadcasts?"
            && matches!(&*r.node, ExprNode::Const { path } if path.last().is_some_and(|s| s.as_str() == "Base")));
    if base {
        *e = asked.clone();
    }
}

fn each_body(app: &mut App, f: &mut dyn FnMut(&mut Expr, Option<&ClassId>)) {
    for model in &mut app.models {
        let name = model.name.clone();
        for item in &mut model.body {
            match item {
                ModelBodyItem::Method { method, .. } => {
                    let owner = (method.receiver == MethodReceiver::Class).then_some(&name);
                    f(&mut method.body, owner);
                }
                ModelBodyItem::Unknown { expr, .. } => f(expr, None),
                _ => {}
            }
        }
    }
    for class in &mut app.library_classes {
        for method in class.methods_mut() {
            f(&mut method.body, None);
        }
    }
    for controller in &mut app.controllers {
        for item in &mut controller.body {
            match item {
                ControllerBodyItem::Action { action, .. } => f(&mut action.body, None),
                ControllerBodyItem::ClassMethod { method, .. } => f(&mut method.body, None),
                _ => {}
            }
        }
    }
    for test in app.test_modules.iter_mut().flat_map(|m| &mut m.tests) {
        f(&mut test.body, None);
    }
}
