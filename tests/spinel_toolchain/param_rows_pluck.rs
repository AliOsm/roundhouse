//! The native half of `emit_and_run::param_rows_pluck`.

use super::param_rows_pluck_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn rows_of_a_request_are_plucked_natively() {
    app().run_spin_test(TEST).assert_passes();
}
