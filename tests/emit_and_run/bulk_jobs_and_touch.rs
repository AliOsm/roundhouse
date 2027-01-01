//! The Ruby lane of `support/bulk_jobs_and_touch.rs`.

use super::bulk_jobs_and_touch_app::{SCRIPT, app};

#[test]
fn bulk_enqueues_run_no_callback_and_touch_takes_a_time() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("bulk jobs and touches passed"), "{}", run.stdout);
}
