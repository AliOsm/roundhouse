//! The native half of `emit_and_run::formless_builder_handed`.

use super::formless_builder_handed_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_builder_outside_a_form_reaches_the_partials_it_is_handed_to_natively() {
    app().run_spin_test(TEST).assert_passes();
}
