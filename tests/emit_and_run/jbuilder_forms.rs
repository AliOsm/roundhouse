//! The Ruby lane of `support/jbuilder_forms_app.rs`.

use super::jbuilder_forms_app::{TEST, app, formatted_app};

#[test]
fn jbuilder_builds_outside_a_template_and_caches() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn jbuilder_settings_reach_every_builder() {
    formatted_app().run_test(TEST).assert_passes();
}
