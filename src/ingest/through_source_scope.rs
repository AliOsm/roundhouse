//! `has_many :loans, through: :books` where `Book` has `has_many :loans, -> { order(:due) }`: the source's scope joins
//! the through association's own, as Rails' `ThroughReflection#constraints` and `join_scopes` have it. Its conditions
//! and the through's both hold; the through's order leads (`AssociationScope#add_constraints`).

use crate::App;
use crate::dialect::{Association, Model, ModelBodyItem};
use crate::expr::{Expr, ExprNode, Literal};

pub(super) fn fold(app: &mut App) {
    // Not in one pass: a source may be a through association that takes its own source's scope first.
    let mut folded: crate::det::HashSet<(usize, usize)> = Default::default();
    loop {
        let mut updates = Vec::new();
        for (i, model) in app.models.iter().enumerate() {
            for (j, item) in model.body.iter().enumerate() {
                let ModelBodyItem::Association { assoc, .. } = item else {
                    continue;
                };
                if folded.contains(&(i, j)) {
                    continue;
                }
                let Some((source_model, source)) = source_of(model, &app.models, assoc) else {
                    continue;
                };
                // The source waits for its own source, however far back the scope is.
                let waits = unread_behind(source_model, source, &app.models, &folded);
                if waits {
                    continue;
                }
                let Some(scope) = scope_of(source) else {
                    continue;
                };
                if folds(source, &app.models) {
                    let own = scope_of(assoc);
                    updates.push((
                        i,
                        j,
                        own.map_or_else(|| scope.clone(), |own| after(scope, own)),
                    ));
                }
            }
        }
        if updates.is_empty() {
            return;
        }
        for (i, j, joined) in updates {
            folded.insert((i, j));
            if let ModelBodyItem::Association {
                assoc: Association::HasMany { scope, .. } | Association::HasOne { scope, .. },
                ..
            } = &mut app.models[i].body[j]
            {
                *scope = Some(joined);
            }
        }
    }
}

/// Whether a scope behind `assoc`, which goes through too, is still to be folded into it.
fn unread_behind(model: &Model, assoc: &Association, models: &[Model], folded: &crate::det::HashSet<(usize, usize)>) -> bool {
    let (mut at, mut assoc) = (model, assoc);
    for _ in 0..models.len() {
        let Some((source_model, source)) = source_of(at, models, assoc) else { return false };
        let done = models.iter().position(|m| m.name == at.name).is_some_and(|i| {
            at.body
                .iter()
                .rposition(|b| matches!(b, ModelBodyItem::Association { assoc: a, .. } if a.name() == assoc.name()))
                .is_some_and(|j| folded.contains(&(i, j)))
        });
        if done {
            return false;
        }
        if scope_of(source).is_some() {
            return true;
        }
        (at, assoc) = (source_model, source);
    }
    false
}

/// The source association of a through association, and the model that declares it.
fn source_of<'a>(
    model: &'a Model,
    models: &'a [Model],
    assoc: &Association,
) -> Option<(&'a Model, &'a Association)> {
    let (Association::HasMany {
        through: Some(through),
        ..
    }
    | Association::HasOne {
        through: Some(through),
        ..
    }) = assoc
    else {
        return None;
    };
    let hop = model
        .associations()
        .filter(|a| a.name() == through)
        .last()
        .and_then(target_of)?;
    let hop = models.iter().find(|m| &m.name == hop)?;
    Some((hop, hop.through_source(assoc)?))
}

fn target_of(assoc: &Association) -> Option<&crate::ident::ClassId> {
    match assoc {
        Association::HasMany { target, .. }
        | Association::HasOne { target, .. }
        | Association::BelongsTo {
            target,
            polymorphic: false,
            ..
        } => Some(target),
        _ => None,
    }
}

fn scope_of(assoc: &Association) -> Option<&Expr> {
    match assoc {
        Association::HasMany { scope, .. }
        | Association::HasOne { scope, .. }
        | Association::BelongsTo { scope, .. } => scope.as_ref(),
        _ => None,
    }
}

/// The association behind `assoc`, a through one, whose scope `fold` could not make part of it.
pub(crate) fn left_out<'a>(
    model: &'a Model,
    models: &'a [Model],
    assoc: &Association,
) -> Option<&'a Association> {
    let (mut at, mut source) = source_of(model, models, assoc)?;
    // A cycle of through associations is no chain Rails can read either.
    for _ in 0..models.len() {
        if scope_of(source).is_some() && !folds(source, models) {
            return Some(source);
        }
        (at, source) = source_of(at, models, source)?;
    }
    None
}

/// Whether the scope of `source` says the same when it is part of the scope of an association through it: only
/// conditions and orders. Rails reads no more of it there (a `limit` or a `select` is dropped).
fn folds(source: &Association, models: &[Model]) -> bool {
    let Some(target) = target_of(source).and_then(|t| models.iter().find(|m| &m.name == t)) else {
        return false;
    };
    scope_of(source).is_some_and(|scope| only_conditions(scope, target, 0))
}

fn only_conditions(scope: &Expr, target: &Model, depth: usize) -> bool {
    let ExprNode::Send {
        recv,
        method,
        args,
        block: None,
        ..
    } = &*scope.node
    else {
        return false;
    };
    if !recv
        .as_ref()
        .is_none_or(|r| only_conditions(r, target, depth))
        || !args.iter().all(is_plain)
    {
        return false;
    }
    match method.as_str() {
        "where" => true,
        "not" => recv.as_ref().is_some_and(|r| matches!(&*r.node, ExprNode::Send { method, args, .. } if method.as_str() == "where" && args.is_empty())),
        "order" => !args.is_empty(),
        name => {
            depth < 8
                && args.is_empty()
                && target.scopes().filter(|s| s.name.as_str() == name).last().is_some_and(|s| s.params.is_empty() && only_conditions(&s.body, target, depth + 1))
        }
    }
}

/// A value that is the same on whichever relation the scope runs.
fn is_plain(e: &Expr) -> bool {
    let mut plain = !matches!(
        &*e.node,
        ExprNode::Lambda { .. } | ExprNode::SelfRef | ExprNode::Ivar { .. } | ExprNode::Var { .. }
    );
    e.node.for_each_child(&mut |c| plain = plain && is_plain(c));
    plain
}

/// `scope` run on what `first` answers.
fn after(scope: &Expr, first: &Expr) -> Expr {
    let mut out = scope.clone();
    let mut head = &mut out;
    while let ExprNode::Send { recv, .. } = &mut *head.node {
        match recv {
            Some(inner) => head = inner,
            None => {
                *recv = Some(first.clone());
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(source: &str) -> Expr {
        crate::ingest::expr::ingest_ruby_program(source, "scope.rb").expect("a scope")
    }

    #[test]
    fn the_through_associations_order_leads() {
        let joined = after(
            &read("where(open: true).order(:due)"),
            &read("order(:title)"),
        );
        assert_eq!(
            crate::emit::ruby::emit_expr(&joined),
            "order(:title).where(open: true).order(:due)"
        );
    }
}
