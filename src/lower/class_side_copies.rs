//! Class methods a class takes from the ones above it, written out on the class itself.
//!
//! A query in a class method is lowered with the table, and the `type`, of the class that holds it, so one
//! that Ruby would inherit answers for the wrong class: an abstract parent has no table, and a
//! single-table-inheritance base answers every subclass's rows.

use crate::dialect::{MethodDef, MethodReceiver, Param};
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::{Symbol, VarId};
use crate::ingest::app::{calls_bare_super, calls_super, redirect_class_super};

/// `scopes`, and the class methods that reach a query on `self`, by themselves or through one another.
pub(crate) fn querying(scopes: Vec<Symbol>, methods: &[&MethodDef]) -> Vec<Symbol> {
    use super::sti_scope::{STI_RELATION_METHODS, STI_SEEDING_METHODS};
    let mut names = scopes;
    loop {
        let before = names.len();
        for method in methods.iter().filter(|m| m.receiver == MethodReceiver::Class) {
            if !names.contains(&method.name)
                && sends_to_self(&method.body, &|sent| {
                    STI_RELATION_METHODS.contains(&sent) || STI_SEEDING_METHODS.contains(&sent) || names.iter().any(|n| n.as_str() == sent)
                })
            {
                names.push(method.name.clone());
            }
        }
        if names.len() == before {
            return names;
        }
    }
}

/// One method's definitions from the class up (`own`: the first is the class's), as the class writes them: each `super` is a call to
/// the next definition, kept under a name of its own. Nothing when there is nothing to take, or when a `super` can't be written as a
/// call: a copy would run its original, and that one's `super`, once more. `kept` begins those names, and is the caller's own: what
/// one pass kept is a definition like any other to the next.
pub(crate) fn copies(definitions: &[&MethodDef], own: bool, kept: &str) -> Vec<MethodDef> {
    let mut out: Vec<MethodDef> = Vec::new();
    for (depth, definition) in definitions.iter().enumerate() {
        let mut method = (*definition).clone();
        let ends = !calls_super(&method.body);
        if !ends && (depth + 1 == definitions.len() || !super_as_call(&mut method, &super_name(kept, depth + 1, &definition.name), definitions[depth + 1..].iter().any(|d| d.block_param.is_some() || yields(&d.body)))) {
            return Vec::new();
        }
        if depth > 0 {
            method.name = super_name(kept, depth, &definition.name);
        }
        out.push(method);
        if ends {
            break;
        }
    }
    if own && out.len() == 1 { Vec::new() } else { out }
}

fn super_name(kept: &str, depth: usize, name: &Symbol) -> Symbol {
    Symbol::from(format!("{kept}{}_{}", if depth == 1 { String::new() } else { depth.to_string() }, name.as_str()))
}

fn super_as_call(method: &mut MethodDef, target: &Symbol, yields: bool) -> bool {
    let plain = method.params.iter().all(|p| !p.rest && !p.forwarding && !p.from_keyword && !p.from_kwrest);
    if method.has_anonymous_block || (calls_bare_super(&method.body) && !plain) {
        return false;
    }
    let span = method.body.span;
    let var = |p: &Param| Expr::new(span, ExprNode::Var { id: VarId(0), name: p.name.clone() });
    let (keywords, positional): (Vec<&Param>, Vec<&Param>) = method.params.iter().partition(|p| p.keyword);
    let mut forwarded: Vec<Expr> = positional.into_iter().map(var).collect();
    if !keywords.is_empty() {
        let key = |p: &Param| Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: p.name.clone() } });
        forwarded.push(Expr::new(span, ExprNode::Hash { entries: keywords.into_iter().map(|p| (key(p), var(p))).collect(), kwargs: true }));
    }
    // A `super` hands on the block the method was called with, named or not.
    if yields && method.block_param.is_none() {
        method.block_param = Some(Param::positional(Symbol::from("__super_block")));
    }
    let block = method.block_param.as_ref().map(var);
    redirect_class_super(&mut method.body, target, &forwarded, block.as_ref());
    true
}

fn yields(e: &Expr) -> bool {
    let mut found = matches!(&*e.node, ExprNode::Yield { .. });
    e.node.for_each_child(&mut |c| found = found || yields(c));
    found
}

fn sends_to_self(expr: &Expr, query: &dyn Fn(&str) -> bool) -> bool {
    if let ExprNode::Send { recv, method, .. } = &*expr.node
        && recv.as_ref().is_none_or(|r| matches!(&*r.node, ExprNode::SelfRef))
        && query(method.as_str())
    {
        return true;
    }
    let mut found = false;
    expr.node.for_each_child(&mut |child| found = found || sends_to_self(child, query));
    found
}
