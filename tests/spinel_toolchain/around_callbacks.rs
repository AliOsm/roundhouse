//! The native half of `emit_and_run::around_callbacks`.

use super::around_callbacks_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_around_callback_runs_where_rails_runs_it_natively() {
    app().run_spin_test(TEST).assert_passes();
}
