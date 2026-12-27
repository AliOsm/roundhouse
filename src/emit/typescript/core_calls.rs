//! How TypeScript writes the calls of `emit::shared::core_calls` that its emitter's own arms do not.

use super::expr::{gsub_pattern_and_method, js_expr};
use super::js_ast::{Js, JsExpr};
use crate::build_target::BuildTarget;
use crate::emit::shared::core_calls::{CoreCall, Pattern, Replacement, rendered};
use crate::expr::{Expr, ExprNode};

/// `(<function>)(<args>)`: the function's text is fixed, so each argument is read once and may await.
fn apply(e: &Expr, function: &str, args: Vec<Js>) -> Js {
    Js::call(e.span, Js::synth(JsExpr::Raw(format!("({function})"))), args)
}

pub(super) fn emit(e: &Expr) -> Option<Js> {
    let call = rendered(BuildTarget::Typescript, e)?;
    let ExprNode::Send { recv: Some(r), .. } = &*e.node else { return None };
    Some(match &call {
        CoreCall::Append { elem: None, items, .. } => {
            let text = items.iter().map(js_expr).reduce(|a, b| Js::binary(e.span, "+", a, b))?;
            Js::new(e.span, JsExpr::Assign { target: js_expr(r), op: "+=", value: text })
        }
        CoreCall::Append { items, .. } => {
            items.iter().fold(js_expr(r), |list, item| apply(e, "(__a, __x) => { __a.push(__x); return __a; }", vec![list, js_expr(item)]))
        }
        CoreCall::ReadOrNil { index, .. } => {
            apply(e, "(__a, __i) => __a[__i < 0 ? __i + __a.length : __i]", vec![js_expr(r), js_expr(index)])
        }
        CoreCall::Replace(replace) => {
            let (pattern, name) = match &replace.pattern {
                Pattern::Str(p) | Pattern::Regex(p) if replace.all => gsub_pattern_and_method(p),
                Pattern::Str(p) | Pattern::Regex(p) => (js_expr(p), "replace"),
            };
            let template = replace.text().map(|t| t.replace('$', "$$")).or_else(|| {
                replace.template(
                    |t| t.replace('$', "$$"),
                    |n, digit_next| match n {
                        0 => "$&".to_string(),
                        // Two digits: JavaScript reads `$12` as the twelfth group.
                        _ if digit_next => format!("$0{n}"),
                        _ => format!("${n}"),
                    },
                    |n| format!("$<{n}>"),
                )
            });
            match (template, &replace.with) {
                (Some(t), _) => Js::method_call(e.span, js_expr(r), name, vec![pattern, Js::str(e.span, t)]),
                // Not passed as it is: JavaScript reads `$&` in a replacement.
                (None, Replacement::Value(v)) => {
                    apply(e, &format!("(__s, __p, __w) => __s.{name}(__p, () => __w)"), vec![js_expr(r), pattern, js_expr(v)])
                }
                _ => return None,
            }
        }
        // By code point: JavaScript's `<` orders UTF-16 units, where Ruby orders bytes.
        CoreCall::Compare { other, .. } => apply(
            e,
            "(__a, __b) => { const __x = [...__a], __y = [...__b]; for (let __i = 0; __i < __x.length && __i < __y.length; __i++) { const __d = __x[__i].codePointAt(0)! - __y[__i].codePointAt(0)!; if (__d !== 0) return Math.sign(__d); } return Math.sign(__x.length - __y.length); }",
            vec![js_expr(r), js_expr(other)],
        ),
        _ => return None,
    })
}
