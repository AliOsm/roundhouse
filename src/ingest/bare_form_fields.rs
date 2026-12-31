//! `text_field :book, :title, class: "k"` with no builder is what Rails' own `f.text_field :title, class: "k"` calls, so it
//! is read as `fields_for(:book, @book) { |f| f.text_field :title, class: "k" }`.

use crate::app::App;
use crate::det::HashSet;
use crate::expr::{Expr, ExprNode, InterpPart, LValue, Literal};
use crate::ident::{Symbol, VarId};

const BUILDER: &str = "rh_bare_field";

pub(super) fn rewrite(app: &mut App) {
    let mut assigned = HashSet::default();
    crate::lower::for_each_hook_body_ref(app, &mut |body| super::formless_fields::assigned_ivars(body, &mut assigned));
    app.views.iter().for_each(|view| super::formless_fields::assigned_ivars(&view.body, &mut assigned));
    let own: HashSet<Symbol> = app
        .library_classes
        .iter()
        .filter(|lc| lc.name.0.as_str().ends_with("Helper"))
        .flat_map(|lc| lc.methods().map(|m| m.name.clone()))
        .chain(app.helper_method_index.keys().chain(app.helper_method_declarers.keys()).cloned())
        .collect();
    for view in &mut app.views {
        write(&mut view.body, &assigned, &own);
    }
}

fn write(e: &mut Expr, assigned: &HashSet<Symbol>, own: &HashSet<Symbol>) {
    e.node.for_each_child_mut(&mut |c| write(c, assigned, own));
    let span = e.span;
    let ExprNode::Send { recv: None, method, args, block, .. } = &mut *e.node else { return };
    // `collection_select` has a pass of its own, and a button or a `fields_for` takes no object's name.
    if own.contains(method)
        || matches!(method.as_str(), "submit" | "button" | "fields_for" | "collection_select")
        || crate::lower::view::classify_form_builder_method(method.as_str()).is_none()
        || args.len() < 2
    {
        return;
    }
    let at = |node: ExprNode| Expr::new(span, node);
    let plain = match &*args[0].node {
        ExprNode::Lit { value: Literal::Sym { value } } => Some(value.clone()),
        ExprNode::Lit { value: Literal::Str { value } } => Some(Symbol::from(value.as_str())),
        ExprNode::Lit { value: Literal::Nil } => Some(Symbol::from("")),
        _ => None,
    };
    let name = match &*args[0].node {
        _ if plain.as_ref().is_some_and(|name| name.as_str().is_empty()) => at(ExprNode::Lit { value: Literal::Str { value: String::new() } }),
        ExprNode::Lit { .. } | ExprNode::StringInterp { .. } => args[0].clone(),
        // `object_name.to_s` in Rails, where `fields_for` would take a record here for the object.
        _ => at(ExprNode::StringInterp { parts: vec![InterpPart::Expr { expr: args[0].clone() }] }),
    };
    // A select's choices may be a Hash too, ahead of its options.
    let options = if method.as_str().ends_with("select") { 3 } else { 2 };
    let given = args.iter_mut().skip(options).find_map(|arg| match &mut *arg.node {
        ExprNode::Hash { entries, .. } => {
            let object = entries.iter().position(|(k, _)| matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "object"))?;
            Some(entries.remove(object).1)
        }
        _ => None,
    });
    let record = given
        .filter(|given| !matches!(&*given.node, ExprNode::Lit { value: Literal::Nil }))
        .or_else(|| plain.filter(|name| assigned.contains(name)).map(|name| at(ExprNode::Ivar { name })));
    let var = |name: &str| at(ExprNode::Var { id: VarId(0), name: Symbol::from(name) });
    let send = |recv: Expr, method: &str, args: Vec<Expr>, block: Option<Expr>| {
        at(ExprNode::Send { recv: Some(recv), method: Symbol::from(method), args, block, parenthesized: true })
    };
    let field = send(var(BUILDER), method.as_str(), args[1..].to_vec(), block.take());
    let body = at(ExprNode::Assign {
        target: LValue::Var { id: VarId(0), name: Symbol::from("_buf") },
        value: send(var("_buf"), "+", vec![send(field, "to_s", vec![], None)], None),
    });
    let block = at(ExprNode::Lambda {
        params: vec![Symbol::from(BUILDER)],
        rest_param: None,
        extra_params: vec![],
        block_param: None,
        block_locals: vec![],
        body,
        block_style: Default::default(),
    });
    *e = at(ExprNode::Send {
        recv: None,
        method: Symbol::from("fields_for"),
        args: std::iter::once(name).chain(record).collect(),
        block: Some(block),
        parenthesized: true,
    });
}
