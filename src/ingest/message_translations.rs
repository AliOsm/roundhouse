//! `validates :name, presence: { message: I18n.t("errors.taken") }`: Rails evaluates the call as the class loads, so every
//! error of the rule has the default locale's text. Written into the validation once the locale files are read, as a
//! String `message:` is.

use crate::app::App;
use crate::dialect::{ModelBodyItem, ValidationRule};
use crate::expr::{Expr, ExprNode, Literal};
use crate::i18n::{Catalog, Translate, Translation};

pub(super) fn write_messages(app: &mut App) {
    let catalog = app.i18n.clone();
    for item in app.models.iter_mut().flat_map(|m| &mut m.body) {
        let ModelBodyItem::Validation { validation, span, .. } = item else { continue };
        if let Some(key) = validation.message_proc.as_ref().and_then(filled_key)
            && fills(&catalog, &key)
        {
            validation.message_proc = None;
            let mut gap = crate::diagnostic::Diagnostic::unsupported(
                *span,
                None,
                format!("validates :{}, message:", validation.attribute),
                format!("the translation `{key}` names a value Rails fills in after the Proc answers; the rule runs with its default message"),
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

/// The key of `I18n.t("key")` with nothing beside it: with values of its own, I18n fills the text in or raises.
fn filled_key(expr: &Expr) -> Option<String> {
    let ExprNode::Send { args, .. } = &*expr.node else { return None };
    match args.as_slice() {
        [key] => match &*key.node {
            ExprNode::Lit { value: Literal::Str { value } } => Some(value.clone()),
            ExprNode::Lit { value: Literal::Sym { value } } => Some(value.to_string()),
            _ => None,
        },
        _ => None,
    }
}

/// Whether Rails, which reads a Proc's answer as a translation, changes it: a value named, or a `%%`.
pub(super) fn filled_in(text: &str) -> bool {
    ["%{", "%<", "%%"].iter().any(|mark| text.contains(mark))
}

/// The Proc messages whose key is built as the app runs, for a target that writes no Ruby: the lookup is a `case`, which
/// those targets do not write inside another expression.
pub(crate) fn drop_computed_keys(app: &mut App, target: &str) -> Vec<crate::diagnostic::Diagnostic> {
    fn computed(e: &Expr) -> bool {
        let here = matches!(&*e.node, ExprNode::Send { recv: Some(recv), args, .. }
            if matches!(&*recv.node, ExprNode::Const { path } if path.last().is_some_and(|p| p.as_str() == "I18n"))
                && !args.first().is_some_and(|key| matches!(&*key.node, ExprNode::Lit { .. })));
        let mut found = here;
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
