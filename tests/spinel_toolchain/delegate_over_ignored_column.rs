//! The native half of `emit_and_run::delegate_over_ignored_column`.

use super::delegate_over_ignored_column_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_delegate_answers_for_an_ignored_column_natively() {
    app().run_spin_test(TEST).assert_passes();
}
