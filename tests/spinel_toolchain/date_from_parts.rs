//! The native half of `emit_and_run::date_from_parts`.

use super::date_from_parts_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_date_is_made_of_a_list_of_parts_natively() {
    app().run_spin_test(TEST).assert_passes();
}
