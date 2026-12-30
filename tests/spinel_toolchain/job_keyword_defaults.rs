//! The native half of `emit_and_run::job_keyword_defaults`.

use super::job_keyword_defaults_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_job_works_its_defaults_out_as_it_runs_natively() {
    app().run_spin_test(TEST).assert_passes();
}
