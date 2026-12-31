//! `validates :name, presence: { message: I18n.t("errors.taken") }`: Rails evaluates the call as the class loads, so every
//! error of the rule has the default locale's text. Written into the validation once the locale files are read, as a
//! String `message:` is.

use crate::app::App;
use crate::dialect::{ModelBodyItem, ValidationRule};
use crate::expr::{Expr, ExprNode, InterpPart, Literal};
use crate::i18n::{Catalog, Translate, Translation};

pub(super) fn write_messages(app: &mut App) {
    let catalog = app.i18n.clone();
    for item in app.models.iter_mut().flat_map(|m| &mut m.body) {
        let ModelBodyItem::Validation { validation, span, .. } = item else { continue };
        if validation.message_proc.take_if(|message| leaves_a_value(&catalog, message)).is_some() {
            let mut gap = crate::diagnostic::Diagnostic::unsupported(
                *span,
                None,
                format!("validates :{}, message:", validation.attribute),
                "a translation it reads names a value Rails fills in after the Proc answers; the rule runs with its default message",
            );
            gap.severity = crate::diagnostic::Severity::Warning;
            super::prism::push(gap);
        }
        let Some(key) = validation.message_translation.take() else { continue };
        let text = match text_of(&catalog, &key, matches!(validation.rules.as_slice(), [ValidationRule::Length { .. }])) {
            Ok(text) => text,
            Err(why) => {
                let mut gap = crate::diagnostic::Diagnostic::unsupported(
                    *span,
                    None,
                    format!("validates :{}, message:", validation.attribute),
                    format!("the translation `{key}` {why}; the rule runs with its default message"),
                );
                gap.severity = crate::diagnostic::Severity::Warning;
                super::prism::push(gap);
                continue;
            }
        };
        match validation.rules.as_mut_slice() {
            [ValidationRule::Length { message, .. }] => *message = Some(text),
            _ => validation.message = Some(text),
        }
    }
}

/// Whether an `I18n.t` anywhere in `expr` can answer a text naming a value: given none of its own, I18n leaves the text
/// as written, and Rails fills it in once the Proc has answered.
fn leaves_a_value(catalog: &Catalog, expr: &Expr) -> bool {
    let mut found = translate_args(expr).is_some_and(|args| call_leaves_a_value(catalog, args));
    expr.node.for_each_child(&mut |c| found = found || leaves_a_value(catalog, c));
    found
}

/// The arguments of `I18n.t(…)` / `I18n.translate(…)`.
fn translate_args(expr: &Expr) -> Option<&[Expr]> {
    let ExprNode::Send { recv: Some(recv), method, args, .. } = &*expr.node else { return None };
    let of_i18n = matches!(&*recv.node, ExprNode::Const { path } if path.last().is_some_and(|p| p.as_str() == "I18n"));
    (of_i18n && matches!(method.as_str(), "t" | "translate")).then_some(args)
}

fn call_leaves_a_value(catalog: &Catalog, args: &[Expr]) -> bool {
    let [key, options @ ..] = args else { return false };
    let entries: Vec<(&str, &Expr)> = options
        .iter()
        .filter_map(|o| if let ExprNode::Hash { entries, .. } = &*o.node { Some(entries) } else { None })
        .flatten()
        .filter_map(|(k, v)| if let ExprNode::Lit { value: Literal::Sym { value } } = &*k.node { Some((value.as_str(), v)) } else { None })
        .collect();
    if entries.iter().any(|(name, _)| !matches!(*name, "default" | "scope" | "locale" | "raise" | "throw")) {
        return false;
    }
    let mut start = String::new();
    if let Some((_, scope)) = entries.iter().find(|(name, _)| *name == "scope") {
        let parts = if let ExprNode::Array { elements, .. } = &*scope.node { elements.iter().collect() } else { vec![*scope] };
        for part in parts {
            let (text, whole) = known_start(part);
            start.push_str(&text);
            if !whole {
                return any_fills(catalog, &start);
            }
            start.push('.');
        }
    }
    let reads = |key: &Expr| {
        let (text, whole) = known_start(key);
        let key = format!("{start}{text}");
        if whole { fills(catalog, &key) } else { any_fills(catalog, &key) }
    };
    let falls_back = entries.iter().filter(|(name, _)| *name == "default").any(|(_, default)| {
        let list = if let ExprNode::Array { elements, .. } = &*default.node { elements.iter().collect() } else { vec![*default] };
        list.into_iter().any(|one| match &*one.node {
            ExprNode::Lit { value: Literal::Sym { .. } } => reads(one),
            ExprNode::Lit { value: Literal::Str { value } } => filled_in(value),
            ExprNode::StringInterp { parts } => parts.iter().any(|p| matches!(p, InterpPart::Text { value } if filled_in(value))),
            _ => false,
        })
    });
    falls_back || reads(key)
}

/// The text a key starts with, and whether that is all of it.
fn known_start(key: &Expr) -> (String, bool) {
    match &*key.node {
        ExprNode::Lit { value: Literal::Str { value } } => (value.clone(), true),
        ExprNode::Lit { value: Literal::Sym { value } } => (value.to_string(), true),
        ExprNode::StringInterp { parts } => match parts.first() {
            Some(InterpPart::Text { value }) => (value.clone(), false),
            _ => (String::new(), false),
        },
        _ => (String::new(), false),
    }
}

/// Whether a text under a key starting with `start` names a value in any locale.
fn any_fills(catalog: &Catalog, start: &str) -> bool {
    let mut locales = catalog.locales();
    locales.push(catalog.locale.clone());
    locales.iter().filter_map(|locale| catalog.catalog_for(locale)).any(|c| c.ordered_nodes().iter().any(|(key, text)| key.starts_with(start) && text.is_some_and(filled_in)))
}

/// Whether Rails, which reads a Proc's answer as a translation, changes it: a value named, or a `%%`.
pub(super) fn filled_in(text: &str) -> bool {
    ["%{", "%<", "%%"].iter().any(|mark| text.contains(mark))
}

/// The Proc messages whose key is built as the app runs, for a target that writes no Ruby: the lookup is a `case`, which
/// those targets do not write inside another expression.
pub(crate) fn drop_computed_keys(app: &mut App, target: &str) -> Vec<crate::diagnostic::Diagnostic> {
    fn computed(e: &Expr) -> bool {
        let mut found = translate_args(e).is_some_and(|args| !args.first().is_some_and(|key| matches!(&*key.node, ExprNode::Lit { .. })));
        e.node.for_each_child(&mut |c| found |= computed(c));
        found
    }
    let mut out = Vec::new();
    for item in app.models.iter_mut().flat_map(|m| &mut m.body) {
        let ModelBodyItem::Validation { validation, span, .. } = item else { continue };
        if validation.message_proc.take_if(|message| computed(message)).is_some() {
            let mut gap = crate::diagnostic::Diagnostic::unsupported(
                *span,
                Some(crate::ident::Symbol::from(target)),
                format!("validates :{}, message:", validation.attribute),
                "a translation key built as the app runs is read only on the Ruby family; the rule runs with its default message",
            );
            gap.severity = crate::diagnostic::Severity::Warning;
            out.push(gap);
        }
    }
    out
}

/// Whether the text of `key` names a value in any locale.
fn fills(catalog: &Catalog, key: &str) -> bool {
    let call = Translate { key: key.to_string(), ..Default::default() };
    catalog.variants(&catalog.locales()).iter().any(|variant| {
        matches!(catalog.resolve_in(&variant.locale, variant.fallbacks.as_deref(), &call), Ok(Translation::One(text)) if filled_in(&text))
    })
}

/// What `I18n.t(key)` answers as the class loads, in the default locale and then its fallbacks.
fn text_of(catalog: &Catalog, key: &str, length: bool) -> Result<String, String> {
    // As I18n splits it: an empty part names nothing.
    let key = key.split('.').filter(|part| !part.is_empty()).collect::<Vec<_>>().join(".");
    let call = Translate { key, ..Default::default() };
    let mut text: Option<String> = None;
    for variant in catalog.variants(std::slice::from_ref(&catalog.locale)) {
        let answer = match catalog.resolve_in(&variant.locale, variant.fallbacks.as_deref(), &call)? {
            Translation::One(text) => text,
            Translation::Missing { key, .. } => format!("Translation missing: {key}"),
            Translation::Plural { .. } => return Err("has plural forms".to_string()),
        };
        if text.as_ref().is_some_and(|t| *t != answer) {
            return Err("is another text in another environment".to_string());
        }
        text = Some(answer);
    }
    let text = text.ok_or("has no locale to be read in")?;
    // What the rule fills in; another name would stay as it is written, as an unread option does.
    let filled = |name: &str| matches!(name, "value" | "attribute" | "model") || (length && name == "count");
    let known = crate::i18n::pieces(&text).is_ok_and(|p| p.iter().all(|p| !matches!(p, crate::i18n::Piece::Name(n) if !filled(n))));
    if known { Ok(text) } else { Err("names a value the rule does not fill in".to_string()) }
}
