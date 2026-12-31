//! What the asset tags' options and Propshaft's helpers are written as before the views are lowered: an option of `true` by what Rails
//! writes for it, and a helper that reads the load path by the module that answers it (`runtime/spinel/propshaft_helper.rb`).

use crate::App;
use crate::build_target::BuildTarget;
use crate::diagnostic::Diagnostic;
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::Symbol;

const TAGS: [&str; 2] = ["stylesheet_link_tag", "javascript_include_tag"];
const PROPSHAFT: [&str; 4] = ["asset_integrity", "compute_asset_path", "all_stylesheets_paths", "app_stylesheets_paths"];

pub fn apply(app: &mut App, target: BuildTarget) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let ruby_family = matches!(target, BuildTarget::Ruby | BuildTarget::Jruby | BuildTarget::Spinel);
    let propshaft = ruby_family && app.gem_lock.as_ref().is_some_and(|lock| lock.has("propshaft"));
    // An app's own helper of the name is the one its views call.
    let names: Vec<&str> = TAGS
        .into_iter()
        .chain(PROPSHAFT.into_iter().filter(|_| propshaft))
        .filter(|name| !app.library_classes.iter().any(|lc| lc.methods().any(|m| m.name.as_str() == *name)))
        .collect();
    let locked = app.gem_lock.as_ref().is_some_and(|lock| lock.has("propshaft"));
    let mut unread = |e: &Expr| {
        if locked && !ruby_family {
            diags.push(Diagnostic::unsupported(e.span, None, "integrity: true", "an asset's integrity is written for Ruby, JRuby and Spinel only".to_string()));
        }
    };
    app.views.iter_mut().for_each(|v| rewrite(&mut v.body, &names, &mut unread));
    for lc in app.library_classes.iter_mut().filter(|lc| lc.is_module && lc.name.0.as_str().ends_with("Helper")) {
        lc.methods_mut().for_each(|m| rewrite(&mut m.body, &names, &mut unread));
    }
    diags
}

fn rewrite(e: &mut Expr, names: &[&str], unread: &mut impl FnMut(&Expr)) {
    e.node.for_each_child_mut(&mut |c| rewrite(c, names, unread));
    let ExprNode::Send { recv: recv @ None, method, args, parenthesized, .. } = &mut *e.node else { return };
    if !names.contains(&method.as_str()) {
        return;
    }
    if PROPSHAFT.contains(&method.as_str()) {
        *recv = Some(super::jbuilder_to_library::const_path(&[Symbol::from("ActionView"), Symbol::from("ViewHelpers")]));
        *parenthesized = true;
        return;
    }
    let folder = if method.as_str() == "stylesheet_link_tag" { "/stylesheets/" } else { "/javascripts/" };
    let Some((options, sources)) = args.split_last_mut() else { return };
    let ExprNode::Hash { entries, .. } = &mut *options.node else { return };
    let is_true = |e: &Expr| matches!(&*e.node, ExprNode::Lit { value: Literal::Bool { value: true } });
    // Of the app's `public/`, and no asset.
    if let Some(at) = entries.iter().position(|(k, v)| literal(k) == Some("skip_pipeline") && is_true(v)) && sources.iter().all(|s| literal(s).is_some()) {
        entries.remove(at);
        for source in sources.iter_mut() {
            let name = literal(source).unwrap_or_default().to_string();
            if !name.starts_with('/') && !name.contains("://") {
                *source = text(&format!("{folder}{name}"), source.span);
            }
        }
    }
    for (name, value) in entries.iter_mut().filter(|(_, v)| is_true(v)) {
        match literal(name) {
            Some("crossorigin") => *value = text("anonymous", value.span),
            Some("nonce") => {
                let nonce = ExprNode::Send { recv: None, method: Symbol::from("content_security_policy_nonce"), args: Vec::new(), block: None, parenthesized: false };
                *value = Expr::new(value.span, nonce);
            }
            // A URL has no hash to write, so Propshaft writes none.
            Some("integrity") if !sources.iter().all(|s| literal(s).is_some_and(|s| s.contains("://") || s.starts_with("//"))) => unread(value),
            _ => {}
        }
    }
}

fn literal(e: &Expr) -> Option<&str> {
    match &*e.node {
        ExprNode::Lit { value: Literal::Sym { value } } => Some(value.as_str()),
        ExprNode::Lit { value: Literal::Str { value } } => Some(value.as_str()),
        _ => None,
    }
}

fn text(value: &str, span: crate::span::Span) -> Expr {
    Expr::new(span, ExprNode::Lit { value: Literal::Str { value: value.into() } })
}
