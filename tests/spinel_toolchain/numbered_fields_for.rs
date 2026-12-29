//! The native half of `emit_and_run::numbered_fields_for`.

use super::numbered_fields_for_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_name_that_ends_in_brackets_is_numbered_by_the_record_natively() {
    app().run_spin_test(TEST).assert_passes();
}
