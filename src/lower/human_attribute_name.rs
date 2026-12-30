//! `Model.human_attribute_name(:attr)` → the String Rails answers, from
//! the model's stamped i18n (`crate::i18n`): its locale's attribute name,
//! else the humanized attribute.
//!
//! Only a literal attribute on a receiver that names a model, a form
//! object with no table included, folds. One worked out as the program runs is typed on an Active Record model and
//! left to the Ruby family's runtime (`apply_dynamic_human_attribute_name` writes the locale's names); the other
//! targets carry no such table and refuse it here.
//! Hook bodies, test bodies and views all reach it (form headers and
//! table columns call it from templates).

use crate::det::HashMap;

use crate::app::App;
use crate::build_target::BuildTarget;
use crate::diagnostic::Diagnostic;
use crate::expr::{Expr, ExprNode, Literal};
use crate::i18n::{Catalog, ModelI18n};
use crate::ident::ClassId;
use crate::ty::Ty;

pub fn apply_human_attribute_name_lowering(app: &mut App, target: BuildTarget) -> Vec<Diagnostic> {
    let ruby_family = matches!(target, BuildTarget::Ruby | BuildTarget::Jruby | BuildTarget::Spinel);
    let index = crate::analyze::SourceMethodIndex::new(app);
    let models: HashMap<ClassId, ModelI18n> = app
        .models
        .iter()
        .filter(|m| !index.class_method(&m.name, "human_attribute_name"))
        .map(|m| (m.name.clone(), m.i18n.clone()))
        .collect();
    let by_locale = ruby_family.then(|| app.i18n.clone());
    let mut computed = Vec::new();
    super::for_each_owned_hook_body(app, &mut |owner, body| rewrite(body, owner, &models, by_locale.as_deref(), &mut computed));
    super::for_each_test_body(app, &mut |body| rewrite(body, None, &models, by_locale.as_deref(), &mut computed));
    for view in &mut app.views {
        rewrite(&mut view.body, None, &models, by_locale.as_deref(), &mut computed);
    }
    if ruby_family {
        return Vec::new();
    }
    let target = Some(crate::ident::Symbol::from(target.as_str()));
    computed
        .into_iter()
        .map(|span| Diagnostic::unsupported(span, target.clone(), "human_attribute_name", "an attribute only known as the program runs is named on the Ruby family and Spinel alone"))
        .collect()
}

/// The model a `human_attribute_name` receiver names: `Article`, or
/// `record.class` on a record of one.
pub(crate) fn receiver_model(recv: &Expr) -> Option<ClassId> {
    match &*recv.node {
        ExprNode::Const { path } => Some(ClassId(crate::ident::Symbol::from(
            path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("::"),
        ))),
        ExprNode::Send { recv: Some(inner), method, args, .. }
            if method.as_str() == "class" && args.is_empty() =>
        {
            match inner.ty.as_ref() {
                Some(Ty::Class { id, .. }) => Some(id.clone()),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The attribute of a foldable `human_attribute_name` call.
pub(crate) fn literal_attribute(args: &[Expr]) -> Option<&str> {
    match args {
        [arg] => match &*arg.node {
            ExprNode::Lit { value: Literal::Sym { value } } => Some(value.as_str()),
            ExprNode::Lit { value: Literal::Str { value } } => Some(value.as_str()),
            _ => None,
        },
        _ => None,
    }
}

/// One attribute worked out as the program runs, with no `locale:` or `default:`.
pub(crate) fn computed_attribute(args: &[Expr]) -> bool {
    matches!(args, [arg] if !matches!(&*arg.node, ExprNode::Lit { .. } | ExprNode::Hash { .. } | ExprNode::Splat { .. }))
}

fn rewrite(expr: &mut Expr, owner: Option<&ClassId>, models: &HashMap<ClassId, ModelI18n>, by_locale: Option<&Catalog>, computed: &mut Vec<crate::span::Span>) {
    expr.node.for_each_child_mut(&mut |c| rewrite(c, owner, models, by_locale, computed));
    let ExprNode::Send { recv, method, args, block: None, .. } = &*expr.node else {
        return;
    };
    if method.as_str() != "human_attribute_name" {
        return;
    }
    // A bare call folds only where analyze typed it: on the class side, not an instance's NoMethodError.
    let model = match recv {
        Some(recv) => receiver_model(recv),
        None if expr.ty == Some(Ty::Str) => owner.cloned(),
        None => None,
    };
    let Some(i18n) = model.and_then(|id| models.get(&id)) else { return };
    let Some(attr) = literal_attribute(args) else {
        if expr.ty == Some(Ty::Str) && computed_attribute(args) {
            computed.push(expr.span);
        }
        return;
    };
    // A strict target has no method to leave the call to, so there the default locale's name stands for every one.
    if by_locale.is_some_and(|catalog| !i18n.same_attribute_name_in_every_locale(catalog, attr)) {
        return;
    }
    let value = i18n.human_attribute_name(attr);
    *expr.node = ExprNode::Lit { value: Literal::Str { value } };
    expr.ty = Some(Ty::Str);
}
