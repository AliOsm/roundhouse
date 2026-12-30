//! `loan.shelf_changed?` and `loan.shelf_previously_changed?` of a `belongs_to :shelf`: whether the key changed, a polymorphic
//! one's type too, or an unsaved record stands where there is no key (`BelongsToAssociation#target_changed?`, Rails 8.1.4).
//!
//! Written on the model only where the app calls the name, and not over a method or a column of it.

use crate::App;
use crate::dialect::{Association, ModelBodyItem};
use crate::expr::{Expr, ExprNode};

const CHANGED: &str = "_changed?";
const PREVIOUSLY: &str = "_previously_changed?";

pub(super) fn expand(app: &mut App) {
    let mut called = std::collections::BTreeSet::new();
    fn walk(e: &Expr, called: &mut std::collections::BTreeSet<String>) {
        if let ExprNode::Send { method, .. } = &*e.node
            && method.as_str().ends_with(CHANGED)
        {
            called.insert(method.as_str().to_string());
        }
        e.node.for_each_child(&mut |c| walk(c, called));
    }
    crate::lower::for_each_emit_body_ref(app, &mut |body| walk(body, &mut called));
    for test in &app.test_modules {
        test.setup
            .iter()
            .chain(test.tests.iter().map(|t| &t.body))
            .for_each(|body| walk(body, &mut called));
    }
    if called.is_empty() {
        return;
    }
    for at in 0..app.models.len() {
        let model = &app.models[at];
        let own = |name: &str| {
            let column = name
                .strip_suffix(PREVIOUSLY)
                .or_else(|| name.strip_suffix(CHANGED))
                .unwrap_or(name);
            model.methods().any(|m| m.name.as_str() == name)
                || model
                    .attributes
                    .fields
                    .keys()
                    .any(|field| field.as_str() == column)
        };
        let mut methods = String::new();
        for assoc in model.associations() {
            let Association::BelongsTo {
                name,
                foreign_key,
                polymorphic,
                foreign_type,
                ..
            } = assoc
            else {
                continue;
            };
            // Its own reader may build the record it is asked for.
            if model.methods().any(|m| m.name == *name) {
                continue;
            }
            for suffix in [PREVIOUSLY, CHANGED] {
                let method = format!("{name}{suffix}");
                if !called.contains(&method) || own(&method) {
                    continue;
                }
                // Not `{foreign_key}_changed?`, which a model may define for itself.
                let changed = |column: &str| match suffix {
                    CHANGED => format!("attribute_changed?(\"{column}\")"),
                    _ => format!("saved_changes.key?(\"{column}\")"),
                };
                let mut asked = changed(foreign_key.as_str());
                if *polymorphic {
                    let kind = foreign_type
                        .as_ref()
                        .map_or_else(|| format!("{name}_type"), |kind| kind.to_string());
                    asked += &format!(" || {}", changed(&kind));
                }
                if suffix == CHANGED {
                    asked += &format!(" || ({foreign_key}.nil? && {name}&.new_record? == true)");
                }
                methods += &format!("  def {method}\n    {asked}\n  end\n\n");
            }
        }
        if methods.is_empty() {
            continue;
        }
        let source = format!("class {} < ApplicationRecord\n{methods}end\n", model.name.0);
        let Some(synth) =
            super::acts_as_votable::synthesize(&source, "<belongs_to>", "belongs_to", app)
        else {
            continue;
        };
        app.models[at].body.extend(
            synth
                .body
                .into_iter()
                .filter(|item| matches!(item, ModelBodyItem::Method { .. })),
        );
    }
}
