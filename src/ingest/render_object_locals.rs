//! `render partial: "cards/card", object: card, locals: opts`, whose
//! `locals:` is a Hash known when it runs. Rails puts the object in it
//! under the partial's name (or `as:`), over a key of that name, so the
//! call becomes `locals: (opts || {}).merge(card: card)`, which the named render
//! of a runtime Hash (`RenderPartial::NamedSplat`) reads. With both kept,
//! the lowering bound the object alone.

use crate::App;
use crate::expr::{BoolOpKind, Expr, ExprNode, Literal};
use crate::ident::Symbol;
use crate::span::Span;

pub(super) fn rewrite(app: &mut App) {
    for view in &mut app.views {
        walk(&mut view.body);
    }
}

fn walk(e: &mut Expr) {
    e.node.for_each_child_mut(&mut walk);
    if let ExprNode::Send { recv: None, method, args, block: None, .. } = &mut *e.node
        && method.as_str() == "render"
        && let [arg] = args.as_mut_slice()
        && let ExprNode::Hash { entries, .. } = &mut *arg.node
    {
        merge(entries);
    }
}

fn merge(entries: &mut Vec<(Expr, Expr)>) -> Option<()> {
    let at = |name: &str| entries.iter().position(|(k, _)| matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == name));
    let (partial, object, locals) = (at("partial")?, at("object")?, at("locals")?);
    if at("collection").is_some() || matches!(&*entries[locals].1.node, ExprNode::Hash { .. }) {
        return None;
    }
    let name = match at("as").map(|i| &*entries[i].1.node) {
        Some(ExprNode::Lit { value: Literal::Sym { value } }) => value.clone(),
        Some(ExprNode::Lit { value: Literal::Str { value } }) => Symbol::from(value.as_str()),
        Some(_) => return None,
        None => match &*entries[partial].1.node {
            ExprNode::Lit { value: Literal::Str { value } } => Symbol::from(value.rsplit('/').next()?),
            _ => return None,
        },
    };
    let key = Expr::new(Span::synthetic(), ExprNode::Lit { value: Literal::Sym { value: name } });
    let given = entries[object].1.clone();
    let opts = entries[locals].1.clone();
    let span = opts.span;
    // `locals: nil` is no locals in Rails.
    let opts = Expr::new(
        span,
        ExprNode::BoolOp { op: BoolOpKind::Or, surface: Default::default(), left: opts, right: Expr::new(span, ExprNode::Hash { entries: Vec::new(), kwargs: false }) },
    );
    entries[locals].1 = Expr::new(
        span,
        ExprNode::Send {
            recv: Some(opts),
            method: Symbol::from("merge"),
            args: vec![Expr::new(span, ExprNode::Hash { entries: vec![(key, given)], kwargs: true })],
            block: None,
            parenthesized: true,
        },
    );
    entries.retain(|(k, _)| !matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if matches!(value.as_str(), "object" | "as")));
    Some(())
}
