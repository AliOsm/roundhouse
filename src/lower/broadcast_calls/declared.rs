//! `broadcasts` and the forms of `broadcasts_to` that `lower::broadcasts` declines (a `partial:`, `locals:`), as the three
//! callbacks turbo-rails declares for them. Only where a record answers `broadcast_*_later_to`: the Ruby family.

use crate::App;
use crate::dialect::{Association, Callback, CallbackHook, CallbackOn, MethodDef, MethodReceiver, MethodVisibility, Model, ModelBodyItem};
use crate::effect::EffectSet;
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::Symbol;
use crate::span::Span;
use crate::ty::Ty;

/// The callbacks' names, which no app writes.
pub(super) const PREFIX: &str = "_rh_broadcast_";

pub(super) fn expand(app: &mut App) {
    for model in &mut app.models {
        if !model.body.iter().any(|item| declared(item).is_some()) {
            continue;
        }
        let owner = model.clone();
        let mut body = Vec::with_capacity(model.body.len());
        for (at, item) in std::mem::take(&mut model.body).into_iter().enumerate() {
            match declared(&item).and_then(|(own_stream, args, span)| callbacks(&owner, own_stream, args, at, span)) {
                Some(items) => body.extend(items),
                None => body.push(item),
            }
        }
        model.body = body;
    }
}

fn declared(item: &ModelBodyItem) -> Option<(bool, &[Expr], Span)> {
    let ModelBodyItem::Unknown { expr, .. } = item else { return None };
    match &*expr.node {
        ExprNode::Send { recv: None, method, args, block: None, .. } => match method.as_str() {
            "broadcasts" => Some((true, args, expr.span)),
            "broadcasts_to" => Some((false, args, expr.span)),
            _ => None,
        },
        _ => None,
    }
}

fn callbacks(model: &Model, own_stream: bool, args: &[Expr], at: usize, span: Span) -> Option<Vec<ModelBodyItem>> {
    if !own_stream && crate::lower::broadcasts::broadcasts_to(model, args).is_ok() {
        return None;
    }
    let (positional, entries) = match args.split_last() {
        Some((last, lead)) => match &*last.node {
            ExprNode::Hash { entries, .. } => (lead, entries.clone()),
            _ => (args, Vec::new()),
        },
        None => (args, Vec::new()),
    };
    // Its own default target, which the class works out as it loads.
    if model.methods().any(|m| m.name.as_str() == "broadcast_target_default") {
        return None;
    }
    let node = |node: ExprNode| Expr::new(span, node);
    let plural = crate::naming::pluralize_snake(&crate::naming::underscore(model.name.0.as_str()).replace('/', "_"));
    let stream = match (own_stream, positional) {
        (true, []) => {
            Expr { ty: Some(Ty::Str), ..node(ExprNode::Lit { value: Literal::Str { value: plural.clone() } }) }
        }
        (true, [stream]) => {
            matches!(&*stream.node, ExprNode::Lit { value: Literal::Str { .. } | Literal::Sym { .. } }).then(|| stream.clone())?
        }
        (false, [stream]) => of_the_record(model, stream).or_else(|| match &*stream.node {
            ExprNode::Lit { value: Literal::Sym { value } } => Some(read(model, value.as_str(), span)),
            ExprNode::Lit { value: Literal::Str { value } } => Some(read(model, value, span)),
            _ => None,
        })?,
        _ => return None,
    };
    let (mut action, mut target, mut rendering) = ("append".to_string(), None, Vec::new());
    for (key, value) in entries {
        let ExprNode::Lit { value: Literal::Sym { value: name } } = &*key.node else { return None };
        match name.as_str() {
            "inserts_by" => match &*value.node {
                ExprNode::Lit { value: Literal::Sym { value } } => action = value.as_str().to_string(),
                _ => return None,
            },
            "target" => {
                let given = match &*value.node {
                    ExprNode::Lambda { .. } => of_the_record(model, &value)?,
                    ExprNode::Lit { .. } => value.clone(),
                    _ => return None,
                };
                target = Some((key.clone(), given));
            }
            // The declaration's `self` is the class, and a callback's the record.
            _ if !written_out(&value) => return None,
            _ => rendering.push((key.clone(), value)),
        }
    }
    if !matches!(action.as_str(), "append" | "prepend" | "replace" | "update" | "before" | "after") {
        return None;
    }
    let call = |method: &str, stream: Option<&Expr>, options: Vec<(Expr, Expr)>| {
        let mut args: Vec<Expr> = stream.into_iter().cloned().collect();
        if !options.is_empty() {
            args.push(node(ExprNode::Hash { entries: options, kwargs: true }));
        }
        let mut e = node(ExprNode::Send { recv: None, method: Symbol::from(method), args, block: None, parenthesized: true });
        e.ty = Some(Ty::Nil);
        e
    };
    // Not left out: `broadcast_replace_later_to` would aim at the record itself.
    let list = node(ExprNode::Lit { value: Literal::Str { value: plural } });
    let target = target.unwrap_or_else(|| (node(ExprNode::Lit { value: Literal::Sym { value: Symbol::from("target") } }), Expr { ty: Some(Ty::Str), ..list }));
    let created = std::iter::once(target).chain(rendering.iter().cloned());
    // turbo-rails has no `broadcast_before_later_to`.
    let (create, created) = match action.as_str() {
        "before" | "after" => {
            let symbol = |name: &str| node(ExprNode::Lit { value: Literal::Sym { value: Symbol::from(name) } });
            ("broadcast_action_later_to".to_string(), std::iter::once((symbol("action"), symbol(&action))).chain(created).collect())
        }
        _ => (format!("broadcast_{action}_later_to"), created.collect()),
    };
    let to = (!own_stream).then_some(&stream);
    let (replace, remove) = if own_stream { ("broadcast_replace_later", "broadcast_remove") } else { ("broadcast_replace_later_to", "broadcast_remove_to") };
    let hooks = [
        ("created", CallbackOn::Create, call(&create, Some(&stream), created)),
        ("updated", CallbackOn::Update, call(replace, to, rendering)),
        ("destroyed", CallbackOn::Destroy, call(remove, to, Vec::new())),
    ];
    let mut out = Vec::new();
    // By the class too: a subclass's own would run in its parent's place.
    let owner = crate::naming::underscore(model.name.0.as_str()).replace('/', "_");
    for (stem, on, body) in hooks {
        let name = Symbol::from(format!("{PREFIX}{owner}_{stem}_{at}"));
        out.push(ModelBodyItem::Callback {
            callback: Callback { hook: CallbackHook::AfterCommit, targets: vec![name.clone()], on: Some(on), also_on: Vec::new(), condition: None, prepend: false },
            leading_comments: Vec::new(),
            leading_blank_line: false,
            span,
        });
        out.push(ModelBodyItem::Method { method: method(model, name, body), leading_comments: Vec::new(), leading_blank_line: false });
    }
    Some(out)
}

/// The value of `->(record) { … }` for the record a callback runs on.
fn of_the_record(model: &Model, value: &Expr) -> Option<Expr> {
    if !matches!(&*value.node, ExprNode::Lambda { .. }) {
        return None;
    }
    let mut value = crate::lower::broadcasts::lambda_value(model, value).ok()?;
    typed(&mut value, model);
    Some(value)
}

/// The class's body, where the lambda is, knows no record's type.
fn typed(e: &mut Expr, model: &Model) {
    e.node.for_each_child_mut(&mut |c| typed(c, model));
    let ExprNode::Send { recv: Some(r), method, args, block: None, .. } = &*e.node else { return };
    if !args.is_empty() || !matches!(&*r.node, ExprNode::SelfRef) || e.ty.as_ref().is_some_and(|t| matches!(t, Ty::Class { .. })) {
        return;
    }
    let read = model.associations().find_map(|a| match a {
        Association::BelongsTo { name, target, optional, .. } if name == method => Some((target.clone(), *optional)),
        _ => None,
    });
    if read.is_none() && e.ty.is_none() && !model.enums.contains_key(method) && !model.methods().any(|m| m.name == *method) {
        e.ty = model.attributes.fields.get(method).cloned();
        return;
    }
    if let Some((id, optional)) = read {
        let class = Ty::Class { id, args: vec![].into() };
        e.ty = Some(if optional { Ty::Union { variants: vec![class, Ty::Nil].into() } } else { class });
    }
}

fn read(model: &Model, name: &str, span: Span) -> Expr {
    let own = Expr::new(span, ExprNode::SelfRef);
    let mut e = Expr::new(span, ExprNode::Send { recv: Some(own), method: Symbol::from(name), args: Vec::new(), block: None, parenthesized: false });
    typed(&mut e, model);
    e
}

fn written_out(e: &Expr) -> bool {
    match &*e.node {
        ExprNode::Lit { .. } => true,
        ExprNode::Hash { entries, .. } => entries.iter().all(|(k, v)| written_out(k) && written_out(v)),
        ExprNode::Array { elements, .. } => elements.iter().all(written_out),
        _ => false,
    }
}

fn method(model: &Model, name: Symbol, body: Expr) -> MethodDef {
    MethodDef {
        name,
        visibility: MethodVisibility::Public,
        unsupported_formals: None,
        has_anonymous_block: false,
        name_span: body.span,
        receiver: MethodReceiver::Instance,
        params: Vec::new(),
        block_param: None,
        body,
        signature: None,
        effects: EffectSet::default(),
        enclosing_class: Some(model.name.0.clone()),
        kind: crate::dialect::AccessorKind::Method,
        is_async: false,
        mutates_self: false,
    }
}
