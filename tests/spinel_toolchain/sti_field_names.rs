//! The native half of `emit_and_run::sti_field_names`.

use super::sti_field_names_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_forms_fields_are_named_by_its_rows_own_class_natively() {
    app().run_spin_test(TEST).assert_passes();
}
