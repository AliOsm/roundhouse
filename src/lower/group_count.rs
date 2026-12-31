//! Grouped-count grounding: `rel.group(:col).count` renames its
//! terminal to `group_count` — Rails' grouped count returns a Hash of
//! group-key => COUNT, a different type than the scalar `count`.
//! Splitting the name keeps both returns monomorphic (a count that
//! answers Integer-or-Hash is exactly the polymorphic-API shape the
//! runtime avoids); the runtime's `group_count` builds the
//! SELECT … GROUP BY and hydrates the Hash.
//!
//! Shape-directed: a zero-arg block-less `count` whose receiver chain
//! contains `group(...)` (directly, or through query refiners such as
//! `having` / `distinct` / `select`). Rails still answers a Hash for
//! those; only the immediate `group.count` pair is simple enough for
//! the Arel fold. Runs on the post-analyze hook with its siblings so
//! every target consumes the grounded form.

use crate::app::App;
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::Symbol;
use crate::ty::Ty;

pub fn apply_group_count_lowering(app: &mut App) {
    super::for_each_hook_body(app, &mut rewrite);
    super::for_each_test_body(app, &mut rewrite);
}

/// The two parts of a grouped-count chain, for the callers that need
/// to look inside one.
pub struct GroupedCount<'a> {
    /// What the `group(...)` is called ON — the chain the group refines.
    /// `None` for an implicit-self body (`scope :by_x, -> {
    /// group(:x).count }`), which has no receiver to root a query at.
    pub base: Option<&'a Expr>,
    /// The `group(...)` arguments, as written.
    pub group_args: &'a [Expr],
}

/// Recognize a grouped count on `expr`, in EITHER spelling: the source
/// `rel.group(:col).count` and the `rel.group(:col).group_count` this
/// pass renames it to.
///
/// One predicate, two readers. The rename below asks it, and so does
/// `lower::arel::build` — which sees the chain at two different points
/// in the pipeline depending on the caller: the transpile driver runs
/// the post-analyze lowerings first (so the terminal arrives renamed),
/// while the emit-only harnesses call `Analyzer` + `emit` directly (so
/// it arrives as `count`). A recognizer keyed on one spelling folds the
/// query under one of those and emits a call to a `group` method no
/// target defines under the other. The QUERY is the same either way —
/// the rename exists to keep the runtime Relation's return
/// monomorphic, which is a fact about the runtime path, not about the
/// SQL.
pub fn grouped_count_parts(expr: &Expr) -> Option<GroupedCount<'_>> {
    let ExprNode::Send { recv: Some(recv), method, args, block: None, .. } = &*expr.node else {
        return None;
    };
    if !matches!(method.as_str(), "count" | "group_count") || !args.is_empty() {
        return None;
    }
    group_in_relation_chain(recv)
}

/// Query methods that refine a grouped relation without changing that
/// it is grouped. `analyze::body::send::grouped_count_ty` walks this
/// same list via [`group_in_relation_chain`]. `group` itself is the
/// stop, not a skip.
pub const COUNT_CHAIN_REFINERS: &[&str] = &[
    "having",
    "distinct",
    "select",
    "where",
    "not",
    "joins",
    "left_outer_joins",
    "left_joins",
    "order",
    "reorder",
    "rewhere",
    "in_order_of",
    "where!",
    "order!",
    "limit",
    "offset",
    "from",
    "includes",
    "preload",
    "eager_load",
    "merge",
    "references",
];

/// Arel may fold only `rel.group(:col).count` — intervening `having` /
/// `distinct` / `select` belong on Relation SQL so GROUP BY, HAVING,
/// and the DISTINCT projection stay in one place (#343).
pub fn group_immediately_precedes_count(expr: &Expr) -> bool {
    let ExprNode::Send { recv: Some(recv), method, args, block: None, .. } = &*expr.node else {
        return false;
    };
    if !matches!(method.as_str(), "count" | "group_count") || !args.is_empty() {
        return false;
    }
    matches!(
        &*recv.node,
        ExprNode::Send { method: gm, block: None, .. } if gm.as_str() == "group"
    )
}

pub fn group_in_relation_chain(expr: &Expr) -> Option<GroupedCount<'_>> {
    let mut cur = expr;
    loop {
        let ExprNode::Send { recv, method, args, block: None, .. } = &*cur.node else {
            return None;
        };
        if method.as_str() == "group" {
            return Some(GroupedCount { base: recv.as_ref(), group_args: args });
        }
        if !keeps_groups(method.as_str(), args) {
            return None;
        }
        cur = recv.as_ref()?;
    }
}

/// The `group(...)` arguments a relation chain gathers, nearest first, past the model's own scopes: `scope` answers a
/// scope's body.
pub(crate) fn groups_past_scopes<'a>(expr: &'a Expr, scope: &dyn Fn(&Symbol) -> Option<&'a Expr>) -> Vec<&'a [Expr]> {
    fn walk<'a>(e: &'a Expr, scope: &dyn Fn(&Symbol) -> Option<&'a Expr>, depth: usize, out: &mut Vec<&'a [Expr]>) {
        match &*e.node {
            ExprNode::Seq { exprs } => {
                if let Some(last) = exprs.last() {
                    walk(last, scope, depth, out);
                }
            }
            ExprNode::Lambda { body, .. } => walk(body, scope, depth, out),
            ExprNode::If { then_branch, else_branch, .. } => {
                walk(then_branch, scope, depth, out);
                walk(else_branch, scope, depth, out);
            }
            ExprNode::Send { recv, method, args, block: None, .. } => {
                if method.as_str() == "group" {
                    out.push(args);
                } else if !keeps_groups(method.as_str(), args) {
                    let Some(body) = scope(method) else { return };
                    // Not without end: two scopes may name each other.
                    if depth < 8 {
                        walk(body, scope, depth + 1, out);
                    }
                }
                if let Some(recv) = recv {
                    walk(recv, scope, depth, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(expr, scope, 0, &mut out);
    out
}

/// Whether a chain is grouped whichever way its scopes go: `flag ? group(:state) : all` is not, nor a body that may
/// leave before its end.
pub(crate) fn always_grouped<'a>(expr: &'a Expr, scope: &dyn Fn(&Symbol) -> Option<&'a Expr>) -> bool {
    fn leaves(e: &Expr) -> bool {
        let mut found = matches!(&*e.node, ExprNode::Return { .. });
        e.node.for_each_child(&mut |c| found = found || leaves(c));
        found
    }
    fn walk<'a>(e: &'a Expr, scope: &dyn Fn(&Symbol) -> Option<&'a Expr>, depth: usize) -> bool {
        !leaves(e) && match &*e.node {
            ExprNode::Seq { exprs } => exprs.last().is_some_and(|last| walk(last, scope, depth)),
            ExprNode::Lambda { body, .. } => walk(body, scope, depth),
            ExprNode::If { then_branch, else_branch, .. } => walk(then_branch, scope, depth) && walk(else_branch, scope, depth),
            ExprNode::Send { recv, method, args, block: None, .. } => {
                if method.as_str() == "group" {
                    return true;
                }
                if !keeps_groups(method.as_str(), args) {
                    let Some(body) = scope(method) else { return false };
                    if depth < 8 && walk(body, scope, depth + 1) {
                        return true;
                    }
                }
                recv.as_ref().is_some_and(|recv| walk(recv, scope, depth))
            }
            _ => false,
        }
    }
    walk(expr, scope, 0)
}

/// Whether a call on a grouped relation answers one grouped the same way: a refiner, or an `except(:order)`.
pub(crate) fn keeps_groups(method: &str, args: &[Expr]) -> bool {
    COUNT_CHAIN_REFINERS.contains(&method) || (matches!(method, "except" | "unscope" | "only") && !drops_groups(method, args))
}

/// Whether `except(:group)`, `unscope(:group)` or an `only` without it takes the groups before it away.
pub(crate) fn drops_groups(method: &str, args: &[Expr]) -> bool {
    let names_group = args.iter().any(|arg| !matches!(&*arg.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() != "group"));
    match method {
        "except" | "unscope" => names_group,
        "only" => !args.iter().any(|arg| matches!(&*arg.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "group")),
        _ => false,
    }
}

/// The model's scopes and class methods whose own chain has a `group(...)`.
pub(crate) fn grouping_scopes(model: &crate::dialect::Model) -> crate::det::HashSet<Symbol> {
    let class_methods = model.methods().filter(|m| m.receiver == crate::dialect::MethodReceiver::Class).map(|m| &m.name);
    model
        .scopes()
        .map(|s| &s.name)
        .chain(class_methods)
        .filter(|name| scope_body(model, name).is_some_and(|body| always_grouped(body, &|name| scope_body(model, name))))
        .cloned()
        .collect()
}

/// The body of the model's own scope, or class method, called `name`: of two class methods, the later.
pub(crate) fn scope_body<'a>(model: &'a crate::dialect::Model, name: &Symbol) -> Option<&'a Expr> {
    let class_method = |m: &&crate::dialect::MethodDef| m.receiver == crate::dialect::MethodReceiver::Class && m.name == *name;
    model.scopes().find(|s| s.name == *name).map(|s| &s.body).or_else(|| model.methods().filter(class_method).last().map(|m| &m.body))
}

pub(crate) fn rewrite_body(expr: &mut Expr) -> bool {
    let mut changed = false;
    expr.node.for_each_child_mut(&mut |c| {
        if rewrite_body(c) {
            changed = true;
        }
    });
    rewrite_node(expr) || changed
}

fn rewrite(expr: &mut Expr) {
    let _ = rewrite_body(expr);
}

/// `rel.group(:col).sum(:n)` / `.count(:n)` → the runtime's Hash-answering twin. Not the Integer sum by the column
/// name: the typer read the schema, and its value type is what callers were checked against.
fn rewrite_column_aggregate(expr: &mut Expr) -> bool {
    let ExprNode::Send { recv: Some(recv), method, args, block: None, .. } = &*expr.node else { return false };
    // Not the chain alone: the typer has followed a scope that groups, or that a group stands behind.
    let grouped = group_in_relation_chain(recv).is_some() || typed_grouped(expr, recv);
    if !takes_column(args) || !grouped || !may_be_relation(recv) {
        return false;
    }
    let (name, value) = match method.as_str() {
        "count" | "count_of" => ("group_count_of", Ty::Int),
        "sum" if matches!(&expr.ty, Some(Ty::Hash { value, .. }) if matches!(**value, Ty::Int)) => ("group_sum_integer", Ty::Int),
        "sum" => ("group_sum", Ty::Float),
        _ => return false,
    };
    let ExprNode::Send { method, .. } = &mut *expr.node else { unreachable!() };
    *method = Symbol::from(name);
    if !matches!(expr.ty, Some(Ty::Hash { .. })) {
        expr.ty = Some(Ty::Hash { key: std::sync::Arc::new(Ty::Untyped), value: std::sync::Arc::new(value) });
    }
    true
}

/// Whether the typer answered a Hash for a calculation over a relation, which only a grouped one has.
fn typed_grouped(expr: &Expr, recv: &Expr) -> bool {
    matches!(expr.ty, Some(Ty::Hash { .. })) && recv.ty.as_ref().is_some_and(super::relation_select_block::relation_shaped)
}

/// Not an app class with a `group` of its own, which answers `sum` itself.
fn may_be_relation(recv: &Expr) -> bool {
    recv.ty.as_ref().is_none_or(|t| t.is_unknown() || super::relation_select_block::relation_shaped(t))
}

/// One positional column or SQL string, as Rails' `sum` and `count` take it.
pub(crate) fn takes_column(args: &[Expr]) -> bool {
    matches!(args, [a] if !matches!(&*a.node, ExprNode::Splat { .. } | ExprNode::Hash { .. } | ExprNode::KeywordSplat { .. }))
}

pub(crate) fn rewrite_node(expr: &mut Expr) -> bool {
    if rewrite_column_aggregate(expr) {
        return true;
    }
    // The SOURCE spelling only — `grouped_count_parts` accepts both, so
    // a second pass over an already-renamed tree is a no-op rather than
    // a rename of a rename.
    let is_source_count = matches!(
        &*expr.node,
        // `size` on a relation not loaded yet is Rails' `count(:all)`.
        ExprNode::Send { recv: Some(recv), method, args, block: None, .. }
            if matches!(method.as_str(), "count" | "size") && args.is_empty()
                && (group_in_relation_chain(recv).is_some() || typed_grouped(expr, recv))
                && may_be_relation(recv)
    );
    if is_source_count {
        let ExprNode::Send { method, .. } = &mut *expr.node else { unreachable!() };
        *method = Symbol::from("group_count");
        // The rename is the only thing that knows this call is no longer
        // the `count` the source wrote, so it owns the renamed call's
        // type. Clearing it (what this line used to do) left a Send with
        // a known receiver and no type, which `analyze::diagnostics`
        // reads — it does not re-dispatch — as `send_dispatch_failed`:
        // "no known method `group_count` on Relation[Comment]", against
        // a name the app never wrote, a runtime method that exists
        // (`ActiveRecord::Relation#group_count`) and an RBS signature
        // that declares it. Every target failed the type gate on a
        // feature the pipeline ships (issue #77).
        //
        // A Hash already on the expression is the body-typer's answer
        // (`analyze::body::send::grouped_count_ty`, whose shape test
        // mirrors the match above), and it is the more precise one — it
        // carries the grouped COLUMN's key type. Keep it; fall back to
        // `relation.rbs`'s declared `Hash[untyped, Integer]` when the
        // typer had nothing to say (an untyped receiver, a shape its
        // schema read declined).
        if !matches!(expr.ty, Some(Ty::Hash { .. })) {
            expr.ty = Some(Ty::Hash {
                key: std::sync::Arc::new(Ty::Untyped),
                value: std::sync::Arc::new(Ty::Int),
            });
        }
        return true;
    }
    false
}
