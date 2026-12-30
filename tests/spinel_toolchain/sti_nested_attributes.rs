//! The native half of `emit_and_run::sti_nested_attributes`.

use super::sti_nested_attributes_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_subclass_accepts_attributes_for_its_records_natively() {
    app().run_spin_test(TEST).assert_passes();
}
