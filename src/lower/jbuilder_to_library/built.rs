//! A `Jbuilder` the app's own Ruby makes (`Jbuilder.encode { |json| … }`, a model's `to_builder`), through the runtime's builder as a
//! template that needs one goes (`tree`). `encode` is `new { … }.target!`, and the options of either are settings its block makes first.

use super::{const_path, extract_hash, send, seq, tree, var_ref, Ctx};
use crate::App;
use crate::build_target::BuildTarget;
use crate::diagnostic::Diagnostic;
use crate::expr::{BlockStyle, Expr, ExprNode, LValue, Literal};
use crate::ident::Symbol;
use crate::span::Span;

const BUILDER: &str = "json";

pub(crate) fn apply(app: &mut App, target: BuildTarget) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    if !matches!(target, BuildTarget::Ruby | BuildTarget::Jruby | BuildTarget::Spinel) {
        return diags;
    }
    let ctx = Ctx { defaults: std::rc::Rc::new(app.jbuilder_defaults.clone()), ..Ctx::default() };
    let mut each = |body: &mut Expr| {
        if names_builder(body) {
            lower(body, &ctx, &mut diags);
        }
    };
    crate::lower::for_each_hook_body(app, &mut each);
    crate::lower::for_each_test_body(app, &mut each);
    diags
}

fn is_class(e: &Expr) -> bool {
    matches!(&*e.node, ExprNode::Const { path } if path.iter().map(|s| s.as_str()).filter(|s| !s.is_empty()).eq(["Jbuilder"]))
}

fn names_builder(e: &Expr) -> bool {
    let mut found = is_class(e);
    e.node.for_each_child(&mut |c| found = found || names_builder(c));
    found
}

fn lower(body: &mut Expr, ctx: &Ctx, diags: &mut Vec<Diagnostic>) {
    let before = body.clone();
    let mut why = None;
    normalize(body, ctx, &mut why);
    // `j = Jbuilder.new`, written to statement by statement.
    let mut held = Vec::new();
    builder_locals(body, body, &mut held);
    held.dedup();
    match held.as_slice() {
        [] => {}
        [one] if one.as_str() == BUILDER || !names_local(body, BUILDER) => rename(body, one, &Symbol::from(BUILDER)),
        _ => why = Some("more than one builder is held in a local here"),
    }
    if why.is_none() && tree::rewrite(body, ctx).is_none() {
        why = Some("a statement of its block has no form the runtime's builder takes");
    }
    if let Some(why) = why {
        *body = before;
        let mut at = body.span;
        first_class(body, &mut at);
        diags.push(Diagnostic::unsupported(at, None, "Jbuilder outside a template", why.to_string()));
    }
}

fn first_class(e: &Expr, at: &mut Span) {
    let mut found = None;
    fn walk(e: &Expr, found: &mut Option<Span>) {
        if found.is_none() && is_class(e) && !e.span.is_synthetic() {
            *found = Some(e.span);
        }
        e.node.for_each_child(&mut |c| walk(c, found));
    }
    walk(e, &mut found);
    if let Some(span) = found {
        *at = span;
    }
}

/// Every builder as `Jbuilder.new`, with a block that takes it under one name wherever it is given anything.
fn normalize(e: &mut Expr, ctx: &Ctx, why: &mut Option<&'static str>) {
    e.node.for_each_child_mut(&mut |c| normalize(c, ctx, why));
    let span = e.span;
    let ExprNode::Send { recv: Some(recv), method, args, block, .. } = &mut *e.node else { return };
    let encodes = method.as_str() == "encode";
    if !is_class(recv) || !(encodes || method.as_str() == "new") {
        return;
    }
    let mut first: Vec<Expr> = ctx.defaults.iter().cloned().collect();
    for (key, value) in args.iter().filter_map(extract_hash).flatten() {
        let setting = match &*key.node {
            ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "ignore_nil" => "ignore_nil!",
            ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "deep_format_keys" => "deep_format_keys!",
            _ => {
                *why = Some("it is given a formatter as an object");
                return;
            }
        };
        first.push(send(Some(var_ref(Symbol::from(BUILDER))), setting, vec![value.clone()], None, true));
    }
    let inner = match block.take() {
        None => None,
        Some(block) => {
            let ExprNode::Lambda { params, extra_params, rest_param: None, body, .. } = &*block.node else {
                *why = Some("its block is not written out");
                return;
            };
            let [given] = params.as_slice() else {
                *why = Some("its block does not take the builder alone");
                return;
            };
            if !extra_params.is_empty() {
                *why = Some("its block does not take the builder alone");
                return;
            }
            let mut body = body.clone();
            if given.as_str() != BUILDER {
                if names_local(&body, BUILDER) {
                    *why = Some("its block reads another builder than its own");
                    return;
                }
                rename(&mut body, given, &Symbol::from(BUILDER));
            }
            Some(body)
        }
    };
    let new = if first.is_empty() && inner.is_none() {
        send(Some(const_path(&[Symbol::from("Jbuilder")])), "new", Vec::new(), None, false)
    } else {
        first.extend(inner);
        let block = ExprNode::Lambda {
            params: vec![Symbol::from(BUILDER)],
            rest_param: None,
            extra_params: Vec::new(),
            block_param: None,
            block_locals: Vec::new(),
            body: seq(first),
            block_style: BlockStyle::Do,
        };
        send(Some(const_path(&[Symbol::from("Jbuilder")])), "new", Vec::new(), Some(Expr::new(Span::synthetic(), block)), false)
    };
    *e = if encodes { send(Some(new), "target!", Vec::new(), None, false) } else { new };
    e.inherit_span(span);
}

fn builder_locals(e: &Expr, whole: &Expr, out: &mut Vec<Symbol>) {
    if let ExprNode::Assign { target: LValue::Var { name, .. }, value } = &*e.node
        && matches!(&*value.node, ExprNode::Send { recv: Some(recv), method, .. } if is_class(recv) && method.as_str() == "new")
        && writes_to(whole, name)
    {
        out.push(name.clone());
    }
    e.node.for_each_child(&mut |c| builder_locals(c, whole, out));
}

/// Whether `name` is written to after it is made, and not only read or handed on.
fn writes_to(e: &Expr, name: &Symbol) -> bool {
    let mut found = matches!(&*e.node, ExprNode::Send { recv: Some(recv), method, .. }
        if matches!(&*recv.node, ExprNode::Var { name: n, .. } if n == name)
            && !matches!(method.as_str(), "target!" | "attributes!" | "to_json" | "as_json" | "nil?" | "is_a?"));
    e.node.for_each_child(&mut |c| found = found || writes_to(c, name));
    found
}

fn names_local(e: &Expr, name: &str) -> bool {
    let mut found = match &*e.node {
        ExprNode::Var { name: n, .. } => n.as_str() == name,
        ExprNode::Assign { target: LValue::Var { name: n, .. }, .. } => n.as_str() == name,
        _ => false,
    };
    // Not into a block that takes the name for itself.
    if let ExprNode::Lambda { params, .. } = &*e.node
        && params.iter().any(|p| p.as_str() == name)
    {
        return false;
    }
    e.node.for_each_child(&mut |c| found = found || names_local(c, name));
    found
}

fn rename(e: &mut Expr, from: &Symbol, to: &Symbol) {
    match &mut *e.node {
        ExprNode::Var { name, .. } if name == from => *name = to.clone(),
        ExprNode::Assign { target: LValue::Var { name, .. }, .. } if name == from => *name = to.clone(),
        ExprNode::Lambda { params, .. } if params.contains(from) => return,
        _ => {}
    }
    e.node.for_each_child_mut(&mut |c| rename(c, from, to));
}
