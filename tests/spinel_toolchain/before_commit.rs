//! The native half of `emit_and_run::before_commit`.

use super::before_commit_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_before_commit_runs_where_rails_runs_it_natively() {
    app().run_spin_test(TEST).assert_passes();
}
