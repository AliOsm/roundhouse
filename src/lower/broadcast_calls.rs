//! Rails-API broadcast calls in ORDINARY method bodies.
//!
//! `after_create_commit { article.broadcast_replace_to … }` — a broadcast
//! written inside a callback block — is rewritten where callbacks are
//! synthesized (`model_to_library::markers`). campfire writes its
//! broadcasts the other way: plain methods on a concern,
//!
//! ```text
//! module Message::Broadcasts
//!   def broadcast_create
//!     broadcast_append_to room, :messages, target: [ room, :messages ]
//!   end
//! end
//! ```
//!
//! which no callback walk ever visits. This pass covers both homes those
//! methods can have — a model's own body, and a CONCERN MODULE emitted
//! beside it.
//!
//! The concern half is the reason this is a pass rather than another hook
//! inside `model_to_library`: `Message::Broadcasts` is a library class,
//! not a model, so the rewrite has to resolve its owner (`Message`) from
//! the qualified name to know which associations exist and whose partial
//! the payload renders. A concern nested under a model can only belong to
//! that model — the lexical nesting IS the ownership, which
//! the Rubydex-resolved includes already rely on.

mod declared;
pub(crate) mod records;
pub(crate) mod suppress;

use crate::app::App;
use crate::build_target::BuildTarget;
use crate::dialect::{ControllerBodyItem, Model, ModelBodyItem};
use crate::expr::{Expr, ExprNode};
use crate::ident::ClassId;

use super::model_to_library::broadcasts::{
    rewrite_channel_broadcast_calls, rewrite_rails_broadcast_calls,
};

pub(crate) fn apply_broadcast_calls_lowering(app: &mut App, target: BuildTarget) -> Vec<crate::diagnostic::Diagnostic> {
    // Not CRuby or JRuby: the overlay's `Turbo::Broadcastable` answers every form there.
    let family = matches!(target, BuildTarget::Blog | BuildTarget::Ruby | BuildTarget::Jruby | BuildTarget::Roda | BuildTarget::Spinel);
    if matches!(target, BuildTarget::Ruby | BuildTarget::Jruby | BuildTarget::Spinel) {
        declared::expand(app);
    }
    if family {
        suppress::apply(app, target);
    }
    let mut left = if target == BuildTarget::Spinel {
        records::apply(app)
    } else if family {
        Vec::new()
    } else {
        records::unanswered(app, target)
    };
    // The rewrite reads the owner while its methods are being replaced,
    // so it works from a snapshot. Models are small and this runs once.
    let owners: Vec<Model> = app.models.clone();
    let stems = crate::lower::view_to_library::PartialStems::of(&app.views);

    for model in &mut app.models {
        let Some(owner) = owners.iter().find(|m| m.name == model.name) else { continue };
        for item in &mut model.body {
            let ModelBodyItem::Method { method, .. } = item else { continue };
            method.body = rewrite_rails_broadcast_calls(method.body.clone(), owner, &stems);
        }
    }

    for lc in &mut app.library_classes {
        let Some(owner) = enclosing_model(&lc.name, &owners) else { continue };
        for method in lc.methods_mut() {
            method.body = rewrite_rails_broadcast_calls(method.body.clone(), owner, &stems);
        }
    }

    // The class-side form needs no owner: it carries its stream, target
    // and markup itself. So it applies everywhere a body can be —
    // including the library classes the loop above skipped for having
    // no model behind them, which is exactly where an app puts a
    // broadcaster that is not about one record.
    for model in &mut app.models {
        for item in &mut model.body {
            let ModelBodyItem::Method { method, .. } = item else { continue };
            rewrite_channel_broadcast_calls(&mut method.body);
        }
    }
    for lc in &mut app.library_classes {
        for method in lc.methods_mut() {
            rewrite_channel_broadcast_calls(&mut method.body);
        }
    }
    for controller in &mut app.controllers {
        for item in &mut controller.body {
            match item {
                ControllerBodyItem::Action { action, .. } => {
                    rewrite_channel_broadcast_calls(&mut action.body)
                }
                _ => {}
            }
        }
    }
    left.extend(native_calls(app, target));
    left
}

/// The `Turbo::Native` calls `ingest::turbo_native` left: their options are known only as they run, and no tree has the method.
fn native_calls(app: &App, target: BuildTarget) -> Vec<crate::diagnostic::Diagnostic> {
    fn visit(e: &Expr, own: &dyn Fn(&str) -> bool, target: BuildTarget, out: &mut Vec<crate::diagnostic::Diagnostic>) {
        if let ExprNode::Send { recv, method, .. } = &*e.node
            && recv.as_ref().is_none_or(|r| matches!(&*r.node, ExprNode::SelfRef))
            && crate::ingest::turbo_native::names(method.as_str())
            && !own(method.as_str())
        {
            out.push(crate::diagnostic::Diagnostic::unsupported(
                e.span,
                Some(crate::ident::Symbol::from(target.as_str())),
                "turbo_native",
                format!("`{method}` is written out only where its options are"),
            ));
        }
        e.node.for_each_child(&mut |c| visit(c, own, target, out));
    }
    let own = |name: &str| {
        app.controllers.iter().flat_map(|c| c.actions()).any(|a| a.name.as_str() == name)
            || app.library_classes.iter().flat_map(|c| c.methods()).any(|m| m.name.as_str() == name)
    };
    let mut out = Vec::new();
    app.controllers.iter().flat_map(|c| c.actions()).for_each(|a| visit(&a.body, &own, target, &mut out));
    app.library_classes.iter().filter(|c| c.is_module).flat_map(|c| c.methods()).for_each(|m| visit(&m.body, &own, target, &mut out));
    app.views.iter().for_each(|v| visit(&v.body, &own, target, &mut out));
    out
}

/// `Message::Broadcasts` → the `Message` model, when there is one. Only
/// the immediately-enclosing segment counts: a deeper nesting
/// (`Message::Attachment::Thing`) still belongs to the model it is
/// nested under, which is the first segment.
fn enclosing_model<'a>(name: &ClassId, models: &'a [Model]) -> Option<&'a Model> {
    let outer = name.0.as_str().split("::").next()?;
    if outer == name.0.as_str() {
        return None;
    }
    models.iter().find(|m| m.name.0.as_str() == outer)
}
