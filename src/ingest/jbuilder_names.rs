//! `json.extract! book, *Array.new(3) { |i| "price#{i + 1}".to_sym }` as `json.extract! book, :price1, :price2, :price3`: a
//! list of names that the template's own literals give in full, counted out as Ruby counts it. A splat of anything else is
//! left as it is, for `jbuilder_to_library` to dispatch at run time or to report.

use crate::Symbol;
use crate::expr::{Expr, ExprNode, InterpPart, Literal};

/// More than any object has keys.
const MOST: i64 = 1000;

#[derive(Clone)]
enum Value {
    Int(i64),
    Str(String),
    Sym(String),
}

pub(super) fn spell_out(e: &mut Expr) {
    if let ExprNode::Send {
        recv: Some(recv),
        args,
        ..
    } = &mut *e.node
        && crate::lower::jbuilder_to_library::is_json_receiver(recv)
        && args
            .iter()
            .skip(1)
            .any(|arg| matches!(&*arg.node, ExprNode::Splat { .. }))
    {
        *args = std::mem::take(args)
            .into_iter()
            .enumerate()
            .flat_map(|(at, arg)| {
                (at > 0)
                    .then(|| names(&arg))
                    .flatten()
                    .unwrap_or_else(|| vec![arg])
            })
            .collect();
    }
    e.node.for_each_child_mut(&mut spell_out);
}

fn names(arg: &Expr) -> Option<Vec<Expr>> {
    let ExprNode::Splat { value } = &*arg.node else {
        return None;
    };
    let literal = |value| match value {
        Value::Sym(name) => Some(Literal::Sym {
            value: Symbol::from(name),
        }),
        Value::Str(value) => Some(Literal::Str { value }),
        Value::Int(_) => None,
    };
    list(value)?
        .into_iter()
        .map(|value| {
            Some(Expr::new(
                arg.span,
                ExprNode::Lit {
                    value: literal(value)?,
                },
            ))
        })
        .collect()
}

fn list(e: &Expr) -> Option<Vec<Value>> {
    match &*e.node {
        ExprNode::Array { elements, .. } => elements
            .iter()
            .map(|element| value(element, None))
            .collect(),
        ExprNode::Range {
            begin: Some(begin),
            end: Some(end),
            exclusive,
        } => counted(
            int(begin, None)?,
            int(end, None)?.checked_sub(i64::from(*exclusive))?,
        ),
        ExprNode::Send {
            recv: Some(recv),
            method,
            args,
            block,
            ..
        } => match (method.as_str(), args.as_slice(), block) {
            ("new", [size], Some(block)) if matches!(&*recv.node, ExprNode::Const { path } if matches!(path.as_slice(), [name] if name.as_str() == "Array")) => {
                each(
                    counted(
                        0,
                        int(size, None).filter(|size| *size >= 0)?.checked_sub(1)?,
                    )?,
                    block,
                )
            }
            ("upto", [last], None) => counted(int(recv, None)?, int(last, None)?),
            ("times", [], None) => counted(0, int(recv, None)?.checked_sub(1)?),
            ("map" | "collect", [], Some(block)) => each(list(recv)?, block),
            // None of the values is a list or nil.
            ("flatten" | "compact" | "to_a", [], None) => list(recv),
            _ => None,
        },
        _ => None,
    }
}

fn counted(first: i64, last: i64) -> Option<Vec<Value>> {
    (last.checked_sub(first)? < MOST).then(|| (first..=last).map(Value::Int).collect())
}

fn each(values: Vec<Value>, block: &Expr) -> Option<Vec<Value>> {
    let ExprNode::Lambda {
        params,
        rest_param: None,
        extra_params,
        block_param: None,
        body,
        ..
    } = &*block.node
    else {
        return None;
    };
    let [param] = params.as_slice() else {
        return None;
    };
    if !extra_params.is_empty() {
        return None;
    }
    values
        .iter()
        .map(|given| value(body, Some((param, given))))
        .collect()
}

fn value(e: &Expr, given: Option<(&Symbol, &Value)>) -> Option<Value> {
    Some(match &*e.node {
        ExprNode::Lit {
            value: Literal::Int { value },
        } => Value::Int(*value),
        ExprNode::Lit {
            value: Literal::Str { value },
        } => Value::Str(value.clone()),
        ExprNode::Lit {
            value: Literal::Sym { value },
        } => Value::Sym(value.as_str().to_string()),
        ExprNode::Var { name, .. } => given.filter(|(param, _)| *param == name)?.1.clone(),
        ExprNode::StringInterp { parts } => {
            let mut out = String::new();
            for part in parts {
                match part {
                    InterpPart::Text { value } => out.push_str(value),
                    InterpPart::Expr { expr } => out.push_str(&text(value(expr, given)?)),
                }
            }
            Value::Str(out)
        }
        ExprNode::Send {
            recv: Some(recv),
            method,
            args,
            block: None,
            ..
        } => match (method.as_str(), args.as_slice()) {
            ("+", [by]) => match (value(recv, given)?, value(by, given)?) {
                (Value::Int(a), Value::Int(b)) => Value::Int(a.checked_add(b)?),
                (Value::Str(a), Value::Str(b)) => Value::Str(a + &b),
                _ => return None,
            },
            ("-", [by]) => Value::Int(int(recv, given)?.checked_sub(int(by, given)?)?),
            ("to_s", []) => Value::Str(text(value(recv, given)?)),
            ("to_sym", []) => match value(recv, given)? {
                Value::Int(_) => return None,
                named => Value::Sym(text(named)),
            },
            _ => return None,
        },
        _ => return None,
    })
}

fn int(e: &Expr, given: Option<(&Symbol, &Value)>) -> Option<i64> {
    match value(e, given)? {
        Value::Int(value) => Some(value),
        _ => None,
    }
}

fn text(value: Value) -> String {
    match value {
        Value::Int(value) => value.to_string(),
        Value::Str(text) | Value::Sym(text) => text,
    }
}
