//! The Spinel half of `support/delayed_job_app.rs`.

use super::delayed_job_app::{OWNER_SCRIPT, app, owned, script};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_delayed_call_is_a_row_the_gem_s_worker_runs_natively() {
    let run = app().run_spinel_with_db(&script());
    run.assert_passes();
    assert!(run.stdout.contains("delayed_job passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_owner_of_any_class_is_read_natively() {
    let run = owned("Slip.where.not(owner_type: nil).last&.owner&.name").run_spinel_with_db(OWNER_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("owner passed"), "{}", run.stdout);
}
