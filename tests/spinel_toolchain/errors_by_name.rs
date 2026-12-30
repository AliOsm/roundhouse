//! The native half of `emit_and_run::errors_by_name`.

use super::errors_by_name_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn errors_are_asked_by_a_computed_name_natively() {
    app().run_spin_test(TEST).assert_passes();
}
