//! Not left to the runtime's `ViewHelpers`: its `tag` and `simple_format` take other arguments, and it has no `render`.

//!
//! A bare `simple_format` in a helper goes the same way off CRuby and JRuby, whose runtime answers the call as written.

use crate::app::App;
use crate::build_target::BuildTarget;
use crate::diagnostic::Diagnostic;
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::{ClassId, Symbol};
use crate::lower::tag_builder;
use crate::lower::view_to_library::view_helpers_call;

pub fn apply_view_helper_proxy_lowering(app: &mut App, target: BuildTarget) -> Vec<Diagnostic> {
    let own = app.library_classes.iter().any(|lc| {
        lc.name.0.as_str() == "ActionController::Base"
            && lc.methods().any(|m| m.name.as_str() == "helpers" && m.receiver == crate::dialect::MethodReceiver::Class)
    });
    let mut diags = helper_simple_format(app, target);
    if own {
        return diags;
    }
    let refused = refused_on(target);
    super::for_each_hook_body(app, &mut |body| rewrite(body, refused.as_ref(), &mut diags));
    diags
}

/// Whether a view calls `name`'s methods: a helper, or a module a helper includes.
pub(crate) fn answers_a_view(app: &App, name: &ClassId) -> bool {
    app.helper_modules.contains(name) || app.helper_method_index.values().any(|owner| owner == name)
}

/// Rails' `simple_format` calls `sanitize` on the view, so the app's own would answer it.
fn sanitizes_itself(app: &App) -> bool {
    let name = Symbol::from("sanitize");
    app.helper_method_index.contains_key(&name) || app.view_visible_controller_methods.contains(&name)
}

/// Why a helper's bare `simple_format(args)` is not lowered, if it is not.
pub(crate) fn helper_simple_format_refusal(app: &App, args: &[Expr], span: crate::span::Span) -> Option<&'static str> {
    if sanitizes_itself(app) {
        return Some("it sanitizes with the app's own `sanitize`, which is not lowered");
    }
    simple_format(args, span).err()
}

fn helper_simple_format(app: &mut App, target: BuildTarget) -> Vec<Diagnostic> {
    let name = Symbol::from("simple_format");
    let mut diags = Vec::new();
    if app.native_object_extend || app.helper_method_index.contains_key(&name) || app.view_visible_controller_methods.contains(&name) {
        return diags;
    }
    let refused = refused_on(target);
    let helpers: Vec<ClassId> = app.library_classes.iter().map(|lc| lc.name.clone()).filter(|name| answers_a_view(app, name)).collect();
    if sanitizes_itself(app) {
        return diags;
    }
    fn walk(expr: &mut Expr, refused: Option<&Symbol>, diags: &mut Vec<Diagnostic>) {
        expr.node.for_each_child_mut(&mut |child| walk(child, refused, diags));
        let ExprNode::Send { recv: None, method, args, block: None, .. } = &*expr.node else { return };
        if method.as_str() != "simple_format" {
            return;
        }
        if refused.is_some() {
            diags.push(Diagnostic::unsupported(
                expr.span,
                refused.cloned(),
                "simple_format",
                "a helper's `simple_format` needs the ruby family's HTML sanitizer; this target has none outside a view",
            ));
        } else if let Ok(lowered) = simple_format(args, expr.span) {
            *expr = lowered;
        }
    }
    super::for_each_owned_hook_body(app, &mut |owner, body| {
        if owner.is_some_and(|owner| helpers.contains(owner)) {
            walk(body, refused.as_ref(), &mut diags);
        }
    });
    diags
}

fn refused_on(target: BuildTarget) -> Option<Symbol> {
    (!matches!(
        target,
        BuildTarget::Blog | BuildTarget::Ruby | BuildTarget::Jruby | BuildTarget::Spinel | BuildTarget::Roda | BuildTarget::Futamura
    ))
    .then(|| Symbol::from(target.as_str()))
}

fn rewrite(expr: &mut Expr, refused: Option<&Symbol>, diags: &mut Vec<Diagnostic>) {
    expr.node.for_each_child_mut(&mut |child| rewrite(child, refused, diags));
    let ExprNode::Send { recv: Some(recv), method, args, block, .. } = &*expr.node else { return };
    let builder = is_tag_builder(recv);
    if !builder && !(is_proxy(recv) && matches!(method.as_str(), "simple_format" | "render")) {
        return;
    }
    let mut refuse = |target: Option<&Symbol>, reason: &str| {
        diags.push(Diagnostic::unsupported(expr.span, target.cloned(), "ActionController::Base.helpers", reason));
    };
    if refused.is_some() {
        return refuse(refused, "the view context is the ruby family's `ActionView::ViewHelpers`; this target has none outside a view");
    }
    let lowered = if builder && args.iter().any(has_computed_key) {
        Err("a tag attribute whose name is computed is not lowered")
    } else if builder {
        tag_builder::expand_builder_call(expr, diags).ok_or("only an HTML or custom element of the tag builder is lowered")
    } else if block.is_some() {
        Err("a block is not lowered")
    } else if method.as_str() == "render" {
        render_html(args).map(|html| tag_builder::escaped_html(html, expr.span)).ok_or("only `render(html: …)` is lowered")
    } else {
        simple_format(args, expr.span)
    };
    match lowered {
        Ok(lowered) => *expr = lowered,
        Err(reason) => diags.push(Diagnostic::unsupported(expr.span, None, "ActionController::Base.helpers", reason)),
    }
}

fn simple_format(args: &[Expr], span: crate::span::Span) -> Result<Expr, &'static str> {
    let sanitize = |text: Expr| view_helpers_call("sanitize", vec![tag_builder::to_s(text)]);
    let sanitized = crate::ingest::simple_format_sanitize::sanitized(args, span, &sanitize);
    let form = crate::lower::view::simple_format_form(sanitized.as_deref().unwrap_or(args))?;
    let wrapper = Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: form.wrapper_tag } });
    let mut call = vec![tag_builder::to_s(form.text.clone()), wrapper];
    call.extend(form.html_opts.cloned());
    Ok(tag_builder::safe_helper_call(view_helpers_call("simple_format", call), span))
}

fn render_html(args: &[Expr]) -> Option<Expr> {
    let [only] = args else { return None };
    let ExprNode::Hash { entries, .. } = &*only.node else { return None };
    let [(key, value)] = entries.as_slice() else { return None };
    matches!(&*key.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "html").then(|| value.clone())
}

// Not only the outer names: `data: { name => 1 }` writes one too.
fn has_computed_key(arg: &Expr) -> bool {
    let ExprNode::Hash { entries, .. } = &*arg.node else { return false };
    entries.iter().any(|(k, v)| {
        !matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { .. } | Literal::Str { .. } } | ExprNode::KeywordSplat { .. }) || has_computed_key(v)
    })
}

fn is_tag_builder(e: &Expr) -> bool {
    matches!(&*e.node, ExprNode::Send { recv: Some(r), method, args, block: None, .. }
        if method.as_str() == "tag" && args.is_empty() && is_proxy(r))
}

fn is_proxy(e: &Expr) -> bool {
    matches!(&*e.node, ExprNode::Send { recv: Some(r), method, args, block: None, .. }
        if method.as_str() == "helpers" && args.is_empty()
            && matches!(&*r.node, ExprNode::Const { path }
                if path.iter().map(|p| p.as_str()).skip_while(|p| p.is_empty()).eq(["ActionController", "Base"])))
}
