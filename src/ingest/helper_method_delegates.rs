//! `helper_method :params` names what a view asks the controller for anyway (`ActionView::Helpers::ControllerHelper`).
//! Kept as a method of the app's own, it hid the request's parameters behind one no pass knows.

use crate::app::App;
use crate::dialect::ControllerBodyItem;

// Not `headers`, `response` or `request_forgery_protection_token`: a view reaches those by the declaration alone.
const DELEGATED: &[&str] = &["params", "session", "cookies", "flash", "request", "action_name", "controller_name", "controller_path"];

pub(super) fn drop_declared(app: &mut App) {
    for name in DELEGATED {
        let defined = app.library_classes.iter().any(|lc| lc.methods().any(|m| m.name.as_str() == *name))
            || app.controllers.iter().flat_map(|c| &c.body).any(|item| {
                matches!(item, ControllerBodyItem::Action { action, .. } if action.name.as_str() == *name)
            });
        if !defined {
            let name = crate::ident::Symbol::from(*name);
            app.view_visible_controller_methods.remove(&name);
            app.helper_method_declarers.remove(&name);
        }
    }
}
