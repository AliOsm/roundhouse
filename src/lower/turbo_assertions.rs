//! turbo-rails' `Turbo::TestAssertions` in an integration test, as the checks they make: the status, the media type and an
//! `assert_select`. Written out rather than given to the harness: a `target:` is a record or an id, and Spinel types one method's
//! argument by every call of it.

use crate::App;
use crate::build_target::BuildTarget;
use crate::dialect::TestModule;
use crate::expr::{Expr, ExprNode, InterpPart, Literal};
use crate::ident::{ClassId, Symbol};
use crate::span::Span;
use crate::ty::Ty;

const ASSERTIONS: [&str; 4] = ["assert_turbo_stream", "assert_no_turbo_stream", "assert_turbo_frame", "assert_no_turbo_frame"];

pub fn apply(app: &mut App, target: BuildTarget) {
    if !matches!(target, BuildTarget::Ruby | BuildTarget::Jruby | BuildTarget::Spinel) {
        return;
    }
    let models: crate::det::HashSet<ClassId> = app.models.iter().map(|m| m.name.clone()).collect();
    for tm in &mut app.test_modules {
        // An app's own of the name is its harness's to call.
        if !integration(tm) || tm.helpers.iter().map(|m| &m.name).chain(tm.included_module_methods()).any(|name| ASSERTIONS.contains(&name.as_str())) {
            continue;
        }
        tm.setup.iter_mut().for_each(|b| rewrite(b, &models, target));
        tm.tests.iter_mut().for_each(|t| rewrite(&mut t.body, &models, target));
        tm.helpers.iter_mut().for_each(|m| rewrite(&mut m.body, &models, target));
    }
}

fn integration(tm: &TestModule) -> bool {
    tm.parent.as_ref().is_some_and(|p| p.0.as_str().trim_start_matches("::") == "ActionDispatch::IntegrationTest")
}

fn rewrite(e: &mut Expr, models: &crate::det::HashSet<ClassId>, target: BuildTarget) {
    e.node.for_each_child_mut(&mut |c| rewrite(c, models, target));
    // Spinel's harness has no node set to hand a block, and what the block asks of one refuses the whole file's build.
    let handed = matches!(&*e.node, ExprNode::Send { block: Some(b), .. } if matches!(&*b.node, ExprNode::Lambda { params, .. } if !params.is_empty()));
    if handed && target == BuildTarget::Spinel {
        return;
    }
    if let Some(checks) = checks(e, models) {
        *e = checks;
    }
}

fn checks(e: &Expr, models: &crate::det::HashSet<ClassId>) -> Option<Expr> {
    let ExprNode::Send { recv: None, method, args, block, .. } = &*e.node else { return None };
    let name = method.as_str();
    if !ASSERTIONS.contains(&name) {
        return None;
    }
    let span = e.span;
    let (ids, mut options) = match args.split_last() {
        Some((last, lead)) => match &*last.node {
            ExprNode::Hash { entries, .. } => (lead, entries.clone()),
            _ => (args.as_slice(), Vec::new()),
        },
        None => (args.as_slice(), Vec::new()),
    };
    let mut take = |name: &str| {
        let at = options.iter().position(|(k, _)| matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == name));
        at.map(|i| options.remove(i).1)
    };
    let none = name.starts_with("assert_no_");
    let count = if none { int(0, span) } else { take("count").unwrap_or_else(|| int(1, span)) };
    let mut selector = Selector(Vec::new());
    let mut out = Vec::new();
    if name.ends_with("_stream") {
        let (action, target, targets, status) = (take("action")?, take("target"), take("targets"), take("status"));
        if !ids.is_empty() || !options.is_empty() {
            return None;
        }
        selector.text("turbo-stream");
        selector.attribute("action", text(action)?);
        if let Some(target) = target {
            selector.attribute("target", element(std::slice::from_ref(&target), models)?);
        }
        if let Some(targets) = targets {
            selector.attribute("targets", given_text(targets)?);
        }
        let status = status.unwrap_or_else(|| symbol("ok", span));
        out.push(call(None, "assert_response", vec![status], span));
        let media = call(Some(call(None, "response", Vec::new(), span)), "media_type", Vec::new(), span);
        out.push(call(None, "assert_equal", vec![string("text/vnd.turbo-stream.html", span), media], span));
    } else {
        let given = ["loading", "src", "target"].map(|name| (name, take(name)));
        if ids.is_empty() || !options.is_empty() {
            return None;
        }
        selector.text("turbo-frame");
        selector.attribute("id", element(ids, models)?);
        for (name, value) in given {
            if let Some(value) = value {
                selector.attribute(name, given_text(value)?);
            }
        }
    }
    let counted = Expr::new(span, ExprNode::Hash { entries: vec![(symbol("count", span), count)], kwargs: true });
    let mut select = call(None, "assert_select", vec![selector.expr(span), counted], span);
    if let ExprNode::Send { block: at, .. } = &mut *select.node
        && !none
    {
        *at = block.clone();
    }
    out.push(select);
    Some(Expr::new(span, ExprNode::Seq { exprs: out }))
}

struct Selector(Vec<InterpPart>);

impl Selector {
    fn text(&mut self, text: &str) {
        match self.0.last_mut() {
            Some(InterpPart::Text { value }) => value.push_str(text),
            _ => self.0.push(InterpPart::Text { value: text.to_string() }),
        }
    }

    fn attribute(&mut self, name: &str, value: Vec<InterpPart>) {
        self.text(&format!("[{name}=\""));
        for part in value {
            match part {
                InterpPart::Text { value } => self.text(&value),
                part => self.0.push(part),
            }
        }
        self.text("\"]");
    }

    fn expr(self, span: Span) -> Expr {
        let node = match self.0.as_slice() {
            [InterpPart::Text { value }] => ExprNode::Lit { value: Literal::Str { value: value.clone() } },
            _ => ExprNode::StringInterp { parts: self.0 },
        };
        Expr { ty: Some(Ty::Str), ..Expr::new(span, node) }
    }
}

fn text(e: Expr) -> Option<Vec<InterpPart>> {
    Some(match &*e.node {
        ExprNode::Lit { value: Literal::Str { value } } => vec![InterpPart::Text { value: value.clone() }],
        ExprNode::Lit { value: Literal::Sym { value } } => vec![InterpPart::Text { value: value.as_str().to_string() }],
        ExprNode::Lit { value: Literal::Int { value } } => vec![InterpPart::Text { value: value.to_string() }],
        ExprNode::Lit { value: Literal::Nil } => return None,
        ExprNode::StringInterp { parts } => parts.clone(),
        _ => vec![InterpPart::Expr { expr: e }],
    })
}

/// Not one that may be nil, whose attribute turbo-rails leaves out.
fn given_text(e: Expr) -> Option<Vec<InterpPart>> {
    let sure = matches!(&*e.node, ExprNode::Lit { .. } | ExprNode::StringInterp { .. })
        || matches!(e.ty, Some(Ty::Str | Ty::Sym | Ty::Int))
        || matches!(&*e.node, ExprNode::Send { recv: None, method, .. } if method.as_str().ends_with("_path") || method.as_str().ends_with("_url"));
    if sure { text(e) } else { None }
}

/// A record's element id, or the ids joined. Not one of no known type, which may be either.
fn element(ids: &[Expr], models: &crate::det::HashSet<ClassId>) -> Option<Vec<InterpPart>> {
    let known = |e: &Expr| match e.ty.as_ref().map(Ty::peel_nilable) {
        Some(Ty::Class { id, .. }) => models.contains(id),
        // A fixture, whose reader answers its model's record.
        _ => matches!(&*e.node, ExprNode::Send { recv: None, method, args, block: None, .. }
            if args.len() == 1 && models.contains(&ClassId(Symbol::from(crate::naming::camelize(&crate::naming::singularize(method.as_str())))))),
    };
    let (first, rest) = ids.split_first()?;
    if known(first) {
        if rest.len() > 1 {
            return None;
        }
        let helpers = Expr::new(first.span, ExprNode::Const { path: vec![Symbol::from("ActionView"), Symbol::from("ViewHelpers")] });
        return Some(vec![InterpPart::Expr { expr: call(Some(helpers), "dom_id", ids.to_vec(), first.span) }]);
    }
    let scalar = |e: &Expr| {
        matches!(&*e.node, ExprNode::Lit { .. } | ExprNode::StringInterp { .. })
            || matches!(e.ty, Some(Ty::Str | Ty::Sym | Ty::Int))
            || matches!(&*e.node, ExprNode::Send { method, .. } if method.as_str() == "dom_id")
    };
    if !ids.iter().all(scalar) {
        return None;
    }
    let mut parts = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        if i > 0 {
            parts.push(InterpPart::Text { value: "_".to_string() });
        }
        parts.extend(text(id.clone())?);
    }
    Some(parts)
}

fn call(recv: Option<Expr>, method: &str, args: Vec<Expr>, span: Span) -> Expr {
    Expr::new(span, ExprNode::Send { recv, method: Symbol::from(method), args, block: None, parenthesized: true })
}

fn int(value: i64, span: Span) -> Expr {
    Expr { ty: Some(Ty::Int), ..Expr::new(span, ExprNode::Lit { value: Literal::Int { value } }) }
}

fn symbol(name: &str, span: Span) -> Expr {
    Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: Symbol::from(name) } })
}

fn string(value: &str, span: Span) -> Expr {
    Expr { ty: Some(Ty::Str), ..Expr::new(span, ExprNode::Lit { value: Literal::Str { value: value.to_string() } }) }
}
