//! The native half of `emit_and_run::formless_fields_for`.

use super::formless_fields_for_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn fields_for_outside_a_form_names_and_fills_its_fields_natively() {
    app().run_spin_test(TEST).assert_passes();
}
