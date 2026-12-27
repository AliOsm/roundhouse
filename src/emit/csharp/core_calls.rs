//! How C# writes the calls of `emit::shared::core_calls`.

use super::expr::{emit_expr, emit_lambda, emit_literal};
use super::naming::camel;
use super::ty::csharp_ty;
use crate::build_target::BuildTarget;
use crate::emit::shared::core_calls::{CoreCall, Pattern, Replace, Replacement, block_value, is_compound, is_text, rendered};
use crate::expr::{Expr, ExprNode, Literal};

/// Not the default comparer: it orders by culture, where Ruby orders bytes.
const BYTE_ORDER: &str = "Comparer<string>.Create((__x, __y) => Encoding.UTF8.GetBytes(__x).AsSpan().SequenceCompareTo(Encoding.UTF8.GetBytes(__y)))";

fn quoted(text: &str) -> String {
    emit_literal(&Literal::Str { value: text.to_string() })
}

fn receiver(e: &Expr) -> String {
    let text = emit_expr(e);
    // A cast binds looser than the call written after it.
    if is_compound(e) || text.starts_with("(long)") { format!("({text})") } else { text }
}

fn replace(recv: &str, call: &Replace) -> String {
    let limit = if call.all { "" } else { ", 1" };
    match &call.pattern {
        Pattern::Str(needle) => {
            let with = match (&call.with, call.text()) {
                (_, Some(text)) => quoted(&text),
                (Replacement::Value(v), _) => emit_expr(v),
                _ => unreachable!("support refuses a needle's match that is not known"),
            };
            // Not `string.Replace`: it throws on an empty needle, and has no form for the first match alone.
            format!("((Func<string, string>)(__w => new Regex(Regex.Escape({})).Replace({recv}, _ => __w{limit})))({with})", emit_expr(needle))
        }
        Pattern::Regex(pattern) => {
            let template = call.template(|t| t.replace('$', "$$"), |n, _| format!("${{{n}}}"), |n| format!("${{{n}}}"));
            let with = match (template, &call.with) {
                (Some(t), _) => quoted(&t),
                (None, Replacement::Value(v)) => format!("({}).Replace(\"$\", \"$$\")", emit_expr(v)),
                (None, _) => unreachable!("a pattern's template is written from its pieces"),
            };
            format!("{}.Replace({recv}, {with}{limit})", emit_expr(pattern))
        }
    }
}

pub(super) fn emit(e: &Expr) -> Option<String> {
    let call = rendered(BuildTarget::CSharp, e)?;
    let ExprNode::Send { recv: Some(r), .. } = &*e.node else { return None };
    let recv = receiver(r);
    Some(match &call {
        CoreCall::Append { elem: None, items, .. } => {
            let text: Vec<String> = items.iter().map(receiver).collect();
            format!("({recv} += {})", text.join(" + "))
        }
        CoreCall::Append { items, elem: Some(elem), .. } => {
            let appends: String = items.iter().map(|i| format!("__a.Add({}); ", emit_expr(i))).collect();
            format!("((Func<List<{t}>, List<{t}>>)(__a => {{ {appends}return __a; }}))({recv})", t = csharp_ty(elem))
        }
        // Not `GetValueOrDefault`: it answers a zero where the values are numbers.
        CoreCall::ReadOrNil { elem, index, hash: true } => {
            let found = format!("__found{}", e.span.start);
            format!("({recv}.TryGetValue({}, out var {found}) ? ({}?){found} : null)", emit_expr(index), csharp_ty(elem))
        }
        CoreCall::ReadOrNil { elem, index, .. } => format!(
            "((Func<List<{t}>, long, {t}?>)((__a, __i) => {{ if (__i < 0) __i += __a.Count; return __i < 0 || __i >= __a.Count ? null : __a[(int)__i]; }}))({recv}, {})",
            emit_expr(index),
            t = csharp_ty(elem)
        ),
        CoreCall::Sort { elem } if is_text(elem) => format!("{recv}.OrderBy(__x => __x, {BYTE_ORDER}).ToList()"),
        CoreCall::Sort { .. } => format!("{recv}.OrderBy(__x => __x).ToList()"),
        CoreCall::SortWith { elem, block } => {
            let params: Vec<String> = block.params.iter().map(|p| camel(p.as_str())).collect();
            format!("{recv}.OrderBy(__x => __x, Comparer<{}>.Create(({}) => Math.Sign({}))).ToList()", csharp_ty(elem), params.join(", "), emit_expr(block.body))
        }
        CoreCall::SortBy { block, .. } => {
            let order = if block_value(block.body).ty.as_ref().is_some_and(is_text) { format!(", {BYTE_ORDER}") } else { String::new() };
            format!("{recv}.OrderBy({}{order}).ToList()", emit_lambda(block.params, block.body, false))
        }
        CoreCall::Join { sep, .. } => {
            format!("string.Join({}, {recv}.Select(__x => __x ? \"true\" : \"false\"))", sep.map_or_else(|| "\"\"".to_string(), emit_expr))
        }
        CoreCall::Repeat { elem: None, times } => format!("string.Concat(Enumerable.Repeat({recv}, (int)({})))", emit_expr(times)),
        CoreCall::Repeat { times, .. } => format!("Enumerable.Repeat({recv}, (int)({})).SelectMany(__x => __x).ToList()", emit_expr(times)),
        CoreCall::Replace(call) => replace(&recv, call),
        CoreCall::Compare { ty, other } if is_text(ty) => format!("((long)Math.Sign({BYTE_ORDER}.Compare({recv}, {})))", emit_expr(other)),
        CoreCall::Compare { other, .. } => format!("((long){recv}.CompareTo({}))", emit_expr(other)),
        CoreCall::Power { float: true, exponent } => format!("Math.Pow({recv}, {})", emit_expr(exponent)),
        CoreCall::Power { exponent, .. } => format!("((long)System.Numerics.BigInteger.Pow({recv}, (int)({})))", emit_expr(exponent)),
        _ => return None,
    })
}
