//! An additional instantiation of the same Ruby methods for flat, schema-checked
//! hash reads. The string overload and standalone library keep their own types.
use super::{CONTRACT, parse_library_with_rbs, specialize};
use crate::{
    Symbol, Ty,
    dialect::LibraryClass,
    expr::{Expr, ExprNode as N, Literal},
};

const METHODS: &[(&str, &str)] = &[
    ("where", "filter_hash"),
    ("not", "exclude_hash"),
    ("where_args!", "where_hash_args!"),
    ("add_condition", "add_hash_condition"),
    ("bound_text", "scalar_text"),
    ("hash_conditions", "hash_conditions"),
    ("column_predicate", "column_predicate"),
    ("value_predicate", "value_predicate"),
];

pub(super) fn extend(relation: &mut LibraryClass, source: &str) -> Result<(), String> {
    let sig = format!(
        "{}\n{CONTRACT}\n{}",
        include_str!("../../../runtime/ruby/active_record/relation.rbs"),
        include_str!("../../../runtime/contracts/active_record_hash_read.rbs")
    );
    let classes = parse_library_with_rbs(source.as_bytes(), &sig, "runtime/ruby/active_record/relation.rb")?;
    let instance = classes.iter().find(|c| c.name == relation.name).ok_or("missing Relation")?;
    for &(source_name, name) in METHODS {
        let mut definitions = instance.methods().filter(|m| m.name.as_str() == source_name);
        let Some(method) = definitions.next() else {
            return Err(format!("missing Relation#{source_name}"));
        };
        if definitions.next().is_some() || method.body.span.is_synthetic() {
            return Err(format!("expected one definition of Relation#{source_name}"));
        }
        let mut m = method.clone();
        m.name = name.into();
        let Some(Ty::Fn(sig)) = &m.signature else { return Err(format!("untyped predicate {name}")) };
        let Some((param, ty)) = m.params.iter().zip(sig.params.iter()).find(|(_, p)| {
            matches!(&*p.ty, Ty::Hash { key, value } if **key == Ty::Str && scalar(value)) || scalar(&p.ty)
        }) else {
            return Err(format!("missing scalar or hash input for {name}"));
        };
        let hash = matches!(*ty.ty, Ty::Hash { .. });
        let param = param.name.clone();
        if super::super::params_permit::assigns_local(&m.body, &param) && name != "value_predicate" {
            return Err(format!("reassigned predicate input in {name}"));
        }
        let env = Domain { hash: hash.then_some(&param), scalar: (!hash).then_some(&param) };
        simplify(&mut m.body, &env);
        specialize(&mut m)?;
        discard_each_result(&mut m.body);
        if super::super::params_permit::assigns_local(&m.body, &param) {
            return Err(format!("reassigned predicate input in {name}"));
        }
        relation.add_method(m);
    }
    Ok(())
}

fn scalar(ty: &Ty) -> bool {
    matches!(ty, Ty::Union { variants } if variants.iter().all(|v| matches!(v, Ty::Nil | Ty::Int | Ty::Bool | Ty::Str)))
}

// Only the flat reads admitted by the caller have these properties. No
// alias, codec, enum, join, decimal scale, list or table-qualified key.
struct Domain<'a> {
    hash: Option<&'a Symbol>,
    scalar: Option<&'a Symbol>,
}

fn simplify(e: &mut Expr, domain: &Domain<'_>) {
    if let N::Send { recv: Some(r), method, block: Some(b), args, .. } = &mut *e.node
        && matches!(&*r.node, N::Var {name,..} if Some(name)==domain.hash)
        && method.as_str() == "each"
        && args.is_empty()
        && let N::Lambda { params, body, .. } = &mut *b.node
        && let [_, value] = params.as_slice()
        && !super::super::params_permit::assigns_local(body, value)
    {
        simplify(body, &Domain { hash: None, scalar: Some(value) });
        return;
    }
    if matches!(&*e.node, N::Lambda { .. }) {
        return;
    }
    e.node.for_each_child_mut(&mut |c| simplify(c, domain));
    let N::Send { recv, method, args, block: None, .. } = &mut *e.node else {
        return;
    };
    let receiver = recv.as_ref().and_then(|r| match &*r.node {
        N::Var { name, .. } => Some(name),
        _ => None,
    });
    // Both where and not send the map to a fresh relation from spawn.
    // Follow the typed argument, including when the receiver is a local.
    if matches!(method.as_str(), "where_args!" | "add_condition")
        && args.first().is_some_and(|arg| matches!(&*arg.node, N::Var {name,..} if Some(name)==domain.hash))
    {
        *method =
            if method.as_str() == "where_args!" { "where_hash_args!" } else { "add_hash_condition" }.into();
        return;
    }
    // A method with the same name on another receiver is unrelated.
    if !matches!(method.as_str(), "is_a?" | "nil?" | "include?" | "[]")
        && recv.as_ref().is_some_and(|r| !matches!(&*r.node, N::SelfRef))
    {
        return;
    }
    let answer = match (method.as_str(), args.as_slice()) {
        ("is_a?", [class]) if receiver.is_some() && receiver == domain.hash => {
            let N::Const { path } = &*class.node else { return };
            if !matches!(path.as_slice(), [name] if name.as_str() == "Hash") {
                return;
            }
            true
        }
        ("nil?", []) if receiver.is_some() && receiver == domain.hash => false,
        ("is_a?", [class]) if receiver.is_some() && receiver == domain.scalar => {
            let N::Const { path } = &*class.node else { return };
            if !matches!(path.as_slice(), [name] if matches!(name.as_str(),
                "Hash" | "Set" | "Range" | "Array" | "Relation" | "Base" | "PolymorphicCondition"))
            {
                return;
            }
            false
        }
        ("condition_column" | "hash_column_name" | "own_column_name" | "sql_ident", [value])
        | ("column_bound_value", [_, value])
            if matches!(*value.node, N::Var { .. }) =>
        {
            *e = value.clone();
            return;
        }
        ("include?", [v])
            if receiver.is_some()
                && matches!(&*v.node, N::Lit {value: Literal::Str {value}} if value == ".") =>
        {
            false
        }
        ("enum_column?" | "coded_column?" | "uuid_query_column?" | "hash_has_empty_in?", [v])
            if matches!(*v.node, N::Var { .. }) =>
        {
            false
        }
        // A terminal read cannot observe any attributes seeded for create.
        ("merge_seedable_scope", [v]) if matches!(&*v.node, N::Var {name,..} if Some(name)==domain.hash) => {
            *e.node = N::Lit { value: Literal::Nil };
            e.ty = Some(Ty::Nil);
            return;
        }
        ("[]", [_])
            if recv.as_ref().is_some_and(|r| {
                matches!(&*r.node,
            N::Send {method, recv:Some(obj), ..} if method.as_str() == "schema_decimal_scales"
                && matches!(&*obj.node, N::Ivar {name} if name.as_str()=="model"))
            }) =>
        {
            *e.node = N::Lit { value: Literal::Nil };
            e.ty = Some(Ty::Nil);
            return;
        }
        ("integer_query_limit", [v]) if matches!(*v.node, N::Var { .. }) => {
            *e.node = N::Lit { value: Literal::Int { value: 0 } };
            e.ty = Some(Ty::Int);
            return;
        }
        // This read-only host uses escaped literals rather than bind markers.
        ("bind_literal", [_]) => {
            *method = "scalar_text".into();
            return;
        }
        _ => {
            if let Some((_, name)) = METHODS.iter().find(|(old, _)| *old == method.as_str()) {
                *method = (*name).into();
            }
            return;
        }
    };
    *e.node = N::Lit { value: Literal::Bool { value: answer } };
    e.ty = Some(Ty::Bool);
}

// The return value of each iteration is ignored, including a trailing
// nil synthesized by folding an absent branch.
fn discard_each_result(e: &mut Expr) {
    if let N::Send { method, block: Some(b), .. } = &mut *e.node
        && method.as_str() == "each"
        && let N::Lambda { body, .. } = &mut *b.node
    {
        // A folded conditional can leave its selected sequence nested
        // inside the block's sequence. Only descend in discarded position.
        let mut tail = body;
        while let N::Seq { exprs } = &mut *tail.node {
            if exprs.last().is_some_and(|x| matches!(*x.node, N::Lit { value: Literal::Nil })) {
                exprs.pop();
            }
            let Some(last) = exprs.last_mut() else { break };
            tail = last;
        }
    }
    e.node.for_each_child_mut(&mut discard_each_result);
}
