// Not `Integer#to_d` or `Float#to_d` as written: `to_d` is a `bigdecimal/util` reopen no emitted tree loads and spinel cannot dispatch.
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::{ClassId, Symbol};
use crate::span::Span;
use crate::ty::Ty;

fn bigdecimal() -> Ty {
    Ty::Class { id: ClassId(Symbol::from("BigDecimal")), args: vec![].into() }
}

fn send(span: Span, recv: Option<Expr>, method: &str, args: Vec<Expr>, ty: Ty) -> Expr {
    let mut e = Expr::new(
        span,
        ExprNode::Send { recv, method: Symbol::from(method), args, block: None, parenthesized: true },
    );
    e.ty = Some(ty);
    e
}

/// A String, nil, or a request param's shapes, whose `to_d` the runtime's `loose_to_d` answers.
fn loose(t: &Ty) -> bool {
    match t {
        Ty::Str | Ty::Nil | Ty::Array { .. } => true,
        Ty::Class { id, .. } => matches!(id.0.as_str(), "ActionController::Parameters" | "ActionDispatch::Http::UploadedFile" | "Roundhouse::ParamValue"),
        Ty::Union { variants } => variants.iter().all(loose) && variants.iter().any(|v| matches!(v, Ty::Str)),
        _ => false,
    }
}

pub(crate) fn rewrite_node(expr: &mut Expr) {
    let span = expr.span;
    let ExprNode::Send { recv: Some(r), method, args, block: None, .. } = &*expr.node else {
        return;
    };
    let is_decimal = |t: &Ty| matches!(t, Ty::Class { id, .. } if id.0.as_str() == "BigDecimal");
    let replacement = match (method.as_str(), r.ty.as_ref(), args.as_slice()) {
        ("to_d", Some(t), []) if is_decimal(t) => r.clone(),
        ("to_d", Some(Ty::Int), []) => send(span, None, "BigDecimal", vec![r.clone()], bigdecimal()),
        // Not `BigDecimal(float)`: it needs a precision, and `Float#to_d`'s own digits are what the runtime helper spells.
        ("to_d", Some(Ty::Float), []) => {
            let mut support = Expr::new(span, ExprNode::Const { path: vec![Symbol::from("ActiveSupport")] });
            support.ty = Some(Ty::Class { id: ClassId(Symbol::from("ActiveSupport")), args: vec![].into() });
            let text = send(span, Some(support), "float_decimal_text", vec![r.clone()], Ty::Str);
            send(span, None, "BigDecimal", vec![text], bigdecimal())
        }
        // bigdecimal/util's `String#to_d` and `NilClass#to_d`, and a request param's, which raises for another shape.
        // An untyped receiver too: no emitted tree loads the reopens, so a bare `to_d` would raise where Rails answers.
        ("to_d", t, []) if t.is_none_or(|t| loose(t) || matches!(t, Ty::Untyped | Ty::Var { .. })) => {
            let mut support = Expr::new(span, ExprNode::Const { path: vec![Symbol::from("ActiveSupport")] });
            support.ty = Some(Ty::Class { id: ClassId(Symbol::from("ActiveSupport")), args: vec![].into() });
            send(span, Some(support), "loose_to_d", vec![r.clone()], bigdecimal())
        }
        _ => return,
    };
    *expr = replacement;
}
