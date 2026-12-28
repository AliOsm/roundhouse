//! A model's own `serializable_hash`, through which Rails writes every JSON of the record:
//!
//! ```ruby
//! def serializable_hash(options = nil)
//!   super.except("business_management_token")
//! end
//! ```
//!
//! `as_json` is written beside it, asking it, so that each reader of a model's own `as_json` (`render json:`'s writers, a
//! Relation's, `to_json`) takes this one. Its `super` is `ActiveRecord::Base#serializable_hash`: the columns' own hash is
//! generated under another name (`COLUMNS`), where it hides nothing. A module's counts as the model's, and a parent's.
//!
//! The strict targets write a record's JSON from its columns, so there it is an error: what the method hides would be
//! written.

use crate::app::App;
use crate::dialect::{MethodDef, MethodReceiver, Model};
use crate::ident::{ClassId, Symbol};

const NAME: &str = "serializable_hash";

/// The generated hash of a model's columns, for the Ruby family.
pub(crate) const COLUMNS: &str = "_serializable_columns";

fn instance(method: &MethodDef, name: &str) -> bool {
    method.receiver == MethodReceiver::Instance && method.name.as_str() == name
}

/// The model's `name`, or that of a module it includes, or of one that does, or its parent model's.
fn defined<'a>(app: &'a App, model: &'a Model, name: &str) -> Option<&'a MethodDef> {
    let mut at = Some(model);
    // Bounded: a parent chain written in a circle has no end.
    for _ in 0..32 {
        let model = at?;
        if let Some(own) = model.methods().find(|m| instance(m, name)) {
            return Some(own);
        }
        let mut pending: Vec<ClassId> = crate::analyze::model_includes(model);
        let mut seen: Vec<ClassId> = Vec::new();
        while let Some(id) = pending.pop() {
            if seen.contains(&id) {
                continue;
            }
            if let Some(module) = app.library_classes.iter().find(|lc| lc.is_module && lc.name == id) {
                if let Some(found) = module.methods.iter().find(|m| instance(m, name)) {
                    return Some(found);
                }
                pending.extend(module.includes.iter().cloned());
            }
            seen.push(id);
        }
        at = model.parent.as_ref().and_then(|p| app.models.iter().find(|m| m.name == *p));
    }
    None
}

pub(crate) fn expand(app: &mut App) {
    let wanted: Vec<ClassId> = app
        .models
        .iter()
        .filter(|m| defined(app, m, NAME).is_some() && defined(app, m, "as_json").is_none())
        .map(|m| m.name.clone())
        .collect();
    let source = "class Generated\n  def as_json(options = nil)\n    ActiveSupport::JSON.jsonable(serializable_hash(options))\n  end\nend\n";
    for model in app.models.iter_mut().filter(|m| wanted.contains(&m.name)) {
        if let Some(items) = super::validates_with::ingest_source(source, &model.name) {
            model.body.extend(items);
        }
    }
}

pub(crate) fn refuse(app: &App, target: &str) -> Vec<crate::diagnostic::Diagnostic> {
    app.models
        .iter()
        .filter_map(|m| defined(app, m, NAME))
        .map(|method| {
            crate::diagnostic::Diagnostic::unsupported(
                method.name_span,
                Some(Symbol::from(target)),
                "a model's own serializable_hash",
                "this target writes a record's JSON from its columns, what the method hides among them; the ruby and spinel targets ask it",
            )
        })
        .collect()
}
