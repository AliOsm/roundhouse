//! `before_commit :settle, if: :approved?, on: :create`: a model's own `_before_commit(kind)`, which the runtime calls just
//! ahead of the outermost COMMIT for each record the transaction wrote (`Base._run_before_commits_from`). `kind` is 0 for
//! a create, 1 for an update and 2 for a destroy, as for the commit callbacks.
//!
//! Left as written, and reported: a block with a parameter, a local, a `return` or a `next`, and any option but `if:`, `unless:` and `on:`;
//! and a method the model or a parent of its has registered already, which Rails moves to the later place.

use super::around_callbacks::{all_of, every, needs_its_scope};
use crate::dialect::{AccessorKind, MethodDef, MethodReceiver, MethodVisibility, ModelBodyItem, Param};
use crate::effect::EffectSet;
use crate::expr::{BoolOpKind, Expr, ExprNode, Literal};
use crate::ident::{ClassId, Symbol, VarId};
use crate::span::Span;

// Not `kind`: the bodies are the app's, and may read an attribute of that name.
const KIND: &str = "__before_commit_kind";

pub(super) fn lower_before_commit(app: &mut crate::App) {
    let named: Vec<(ClassId, Option<ClassId>, Vec<Symbol>)> =
        app.models.iter().map(|model| (model.name.clone(), model.parent.clone(), model.body.iter().flat_map(registered).collect())).collect();
    for model in &mut app.models {
        // Bounded: a class written as its own ancestor would never end.
        let of = |class: &ClassId| named.iter().find(|(name, ..)| name == class);
        let above: Vec<&Symbol> = std::iter::successors(model.parent.as_ref().and_then(of), |(_, parent, _)| parent.as_ref().and_then(of))
            .take(64)
            .flat_map(|(.., methods)| methods)
            .collect();
        let own = of(&model.name).map(|(.., methods)| methods.clone()).unwrap_or_default();
        let twice = |method: &Symbol| above.contains(&method) || own.iter().filter(|other| *other == method).count() > 1;
        let mut calls = Vec::new();
        let mut at = None;
        model.body.retain(|item| {
            let ModelBodyItem::Unknown { expr, .. } = item else { return true };
            if registered(item).iter().any(twice) {
                return true;
            }
            let Some(mut statements) = written(expr) else { return true };
            at.get_or_insert(expr.span);
            calls.append(&mut statements);
            false
        });
        let Some(span) = at else { continue };
        // A parent's own come first, as it declared them first.
        let kind = Expr::new(span, ExprNode::Var { id: VarId(0), name: Symbol::from(KIND) });
        calls.insert(0, Expr::new(span, ExprNode::Super { args: Some(vec![kind]), block: None }));
        calls.push(Expr::new(span, ExprNode::Lit { value: Literal::Nil }));
        let method = |name: &str, params: Vec<Param>, body: Expr| ModelBodyItem::Method {
            method: MethodDef {
                visibility: MethodVisibility::Public,
                unsupported_formals: None,
                has_anonymous_block: false,
                name_span: Span::synthetic(),
                name: Symbol::from(name),
                receiver: MethodReceiver::Instance,
                params,
                body,
                signature: None,
                effects: EffectSet::pure(),
                enclosing_class: None,
                kind: AccessorKind::Method,
                is_async: false,
                mutates_self: false,
                block_param: None,
            },
            leading_comments: vec![],
            leading_blank_line: true,
        };
        model.body.push(method("_before_commits?", vec![], Expr::new(span, ExprNode::Lit { value: Literal::Bool { value: true } })));
        model.body.push(method("_before_commit", vec![Param::positional(Symbol::from(KIND))], Expr::new(span, ExprNode::Seq { exprs: calls })));
    }
}

/// Both need `active_record/connection.rb`, which only the Ruby family and Spinel load: elsewhere a `before_commit` would
/// never run, and an `around_*` method would skip what it does when the write stops.
pub(crate) fn refuse_non_ruby(app: &crate::App, target: &str) -> Vec<crate::diagnostic::Diagnostic> {
    let mut out = Vec::new();
    for model in &app.models {
        for method in model.methods() {
            let what = match method.name.as_str() {
                "_before_commit" => "before_commit",
                "_around_exits" => "around callbacks",
                _ => continue,
            };
            out.push(crate::diagnostic::Diagnostic::unsupported(
                method.body.span,
                Some(Symbol::from(target)),
                what,
                format!("{what} in the body of `{}` run only on the Ruby family and Spinel", model.name.0.as_str()),
            ));
        }
    }
    out
}

/// The methods a `before_commit` names.
fn registered(item: &ModelBodyItem) -> Vec<Symbol> {
    let ModelBodyItem::Unknown { expr, .. } = item else { return Vec::new() };
    let ExprNode::Send { recv: None, method, args, .. } = &*expr.node else { return Vec::new() };
    if method.as_str() != "before_commit" {
        return Vec::new();
    }
    args.iter().filter_map(|arg| match &*arg.node {
        ExprNode::Lit { value: Literal::Sym { value } } => Some(value.clone()),
        _ => None,
    }).collect()
}

/// The statements one `before_commit` runs, each under its conditions.
fn written(expr: &Expr) -> Option<Vec<Expr>> {
    let ExprNode::Send { recv: None, method, args, block, .. } = &*expr.node else { return None };
    if method.as_str() != "before_commit" {
        return None;
    }
    let mut run = Vec::new();
    let mut asked: Vec<(bool, Expr)> = Vec::new();
    for arg in args {
        match &*arg.node {
            ExprNode::Lit { value: Literal::Sym { value: name } } => {
                run.push(Expr::new(arg.span, ExprNode::Send { recv: None, method: name.clone(), args: vec![], block: None, parenthesized: false }));
            }
            ExprNode::Hash { entries, .. } => {
                for (key, value) in entries {
                    let ExprNode::Lit { value: Literal::Sym { value: key } } = &*key.node else { return None };
                    match key.as_str() {
                        "if" => asked.push((false, every(value, false)?)),
                        "unless" => asked.push((true, every(value, true)?)),
                        // Ahead of the others, where Rails puts it.
                        "on" => asked.insert(0, (false, on(value)?)),
                        _ => return None,
                    }
                }
            }
            _ => return None,
        }
    }
    if let Some(block) = block {
        let ExprNode::Lambda { params, extra_params, rest_param: None, body, .. } = &*block.node else { return None };
        if !params.is_empty() || !extra_params.is_empty() || needs_its_scope(body) {
            return None;
        }
        run.push(body.clone());
    }
    if run.is_empty() {
        return None;
    }
    let condition = all_of(asked);
    // Asked again for each, as each is a callback of its own.
    Some(run.into_iter().map(|call| match &condition {
        Some(cond) => Expr::new(call.span, ExprNode::If {
            cond: cond.clone(),
            then_branch: call.clone(),
            else_branch: Expr::new(call.span, ExprNode::Lit { value: Literal::Nil }),
        }),
        None => call,
    }).collect())
}

/// `on: :create`, or a list: `kind == 0 || kind == 1`.
fn on(value: &Expr) -> Option<Expr> {
    if let ExprNode::Array { elements, .. } = &*value.node {
        return elements.iter().map(on).collect::<Option<Vec<_>>>()?.into_iter().reduce(|left, right| {
            Expr::new(left.span, ExprNode::BoolOp { op: BoolOpKind::Or, surface: Default::default(), left, right })
        });
    }
    let ExprNode::Lit { value: Literal::Sym { value: event } } = &*value.node else { return None };
    let kind = match event.as_str() {
        "create" => 0,
        "update" => 1,
        "destroy" => 2,
        _ => return None,
    };
    let read = Expr::new(value.span, ExprNode::Var { id: VarId(0), name: Symbol::from(KIND) });
    let this = Expr::new(value.span, ExprNode::Lit { value: Literal::Int { value: kind } });
    Some(Expr::new(value.span, ExprNode::Send { recv: Some(read), method: Symbol::from("=="), args: vec![this], block: None, parenthesized: false }))
}
