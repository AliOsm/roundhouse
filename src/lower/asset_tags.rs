//! What the asset tags' options and Propshaft's helpers are written as before the views are lowered: `crossorigin: true` by the word
//! Rails writes for it, and a helper that reads the load path by the module that answers it (`runtime/spinel/propshaft_helper.rb`).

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
    let Some(ExprNode::Hash { entries, .. }) = args.last_mut().map(|a| &mut *a.node) else { return };
    for (key, value) in entries {
        let name = match &*key.node {
            ExprNode::Lit { value: Literal::Sym { value } } => value.as_str(),
            ExprNode::Lit { value: Literal::Str { value } } => value.as_str(),
            _ => continue,
        };
        if !matches!(&*value.node, ExprNode::Lit { value: Literal::Bool { value: true } }) {
            continue;
        }
        match name {
            "crossorigin" => *value = Expr::new(value.span, ExprNode::Lit { value: Literal::Str { value: "anonymous".into() } }),
            "integrity" => unread(value),
            _ => {}
        }
    }
}
