//! The Spinel lane of `emit_and_run::jbuilder_forms`.

use super::jbuilder_forms_app::{TEST, app, formatted_app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn jbuilder_builds_outside_a_template_and_caches_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn jbuilder_settings_reach_every_builder_on_spinel() {
    formatted_app().run_spin_test(TEST).assert_passes();
}
