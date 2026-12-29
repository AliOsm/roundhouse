//! Not left to the runtime: its `in_batches` without a block is the relation itself, whose `each` and `map` walk the
//! records, not the batches.

use crate::app::App;
use crate::expr::{Expr, ExprNode, LValue};
use crate::ident::{Symbol, VarId};

/// What `Enumerable` gives Rails' `BatchEnumerator`, and an Enumerator of `find_in_batches`.
const ENUMERABLE: &[&str] = &[
    "all?", "any?", "collect", "count", "detect", "each_slice", "each_with_index", "each_with_object", "entries", "filter", "filter_map", "find",
    "find_index", "first", "flat_map", "group_by", "inject", "lazy", "map", "none?", "partition", "reduce", "reject", "select", "sum", "take",
    "to_a", "with_index", "with_object", "zip",
];

pub(super) fn expand(app: &mut App) {
    let own = app.models.iter().any(|m| m.methods().any(|d| is_batches(d.name.as_str())))
        || app.library_classes.iter().any(|c| c.methods().any(|d| is_batches(d.name.as_str())));
    if own {
        return;
    }
    crate::lower::for_each_hook_body(app, &mut rewrite);
    for view in &mut app.views {
        rewrite(&mut view.body);
    }
}

fn is_batches(method: &str) -> bool {
    matches!(method, "in_batches" | "find_in_batches")
}

fn is_blockless_batches(e: &Expr) -> bool {
    matches!(&*e.node, ExprNode::Send { method, block: None, .. } if is_batches(method.as_str()))
}

fn rewrite(e: &mut Expr) {
    e.node.for_each_child_mut(&mut |c| rewrite(c));
    let span = e.span;
    let ExprNode::Send { recv: Some(recv), method, args, block, .. } = &mut *e.node else { return };
    // `.each.with_index(1)`: the blockless `each` is the enumerator again.
    if let ExprNode::Send { recv: Some(batches), method: each, args, block: None, .. } = &mut *recv.node
        && each.as_str() == "each"
        && args.is_empty()
        && is_blockless_batches(batches)
    {
        let batches = batches.clone();
        *recv = batches;
    }
    if !is_blockless_batches(recv) {
        return;
    }
    let records = matches!(&*recv.node, ExprNode::Send { method, .. } if method.as_str() == "find_in_batches");
    let send = |recv: Expr, method: &str, args: Vec<Expr>, block: Option<Expr>| {
        Expr::new(span, ExprNode::Send { recv: Some(recv), method: Symbol::from(method), args, block, parenthesized: true })
    };
    let var = |name: &Symbol| Expr::new(span, ExprNode::Var { id: VarId(0), name: name.clone() });
    let with_block = |batches: &Expr, given: Expr| {
        let mut batches = batches.clone();
        if let ExprNode::Send { block, .. } = &mut *batches.node {
            *block = Some(given);
        }
        batches
    };
    let over = |param: &Symbol, body: Expr| {
        Expr::new(span, ExprNode::Lambda {
            params: vec![param.clone()],
            rest_param: None,
            extra_params: vec![],
            block_param: None,
            block_locals: vec![],
            body,
            block_style: Default::default(),
        })
    };
    let batch = Symbol::from(format!("__batch_{}", span.start));
    match method.as_str() {
        "each" if args.is_empty() && block.is_some() => {
            let given = block.take().expect("checked");
            *e = with_block(recv, given);
        }
        "each_record" if args.is_empty() && block.is_some() && !records => {
            let walk = send(var(&batch), "each", vec![], block.take());
            *e = with_block(recv, over(&batch, walk));
        }
        name if ENUMERABLE.contains(&name) => {
            let all = Symbol::from(format!("__batches_{}", span.start));
            let empty = Expr::new(span, ExprNode::Array { elements: vec![], style: Default::default() });
            let hold = Expr::new(span, ExprNode::Assign { target: LValue::Var { id: VarId(0), name: all.clone() }, value: empty });
            let gather = with_block(recv, over(&batch, send(var(&all), "push", vec![var(&batch)], None)));
            // Not `with_index` on the Array, which is an Enumerator's alone.
            let (list, name) = match (name, args.is_empty()) {
                ("with_index", true) => (var(&all), "each_with_index"),
                ("with_index", false) => (send(var(&all), "each", vec![], None), "with_index"),
                ("with_object", _) => (var(&all), "each_with_object"),
                _ => (var(&all), name),
            };
            let walked = send(list, name, std::mem::take(args), block.take());
            *e = Expr::new(span, ExprNode::Seq { exprs: vec![hold, gather, walked] });
        }
        _ => {}
    }
}
