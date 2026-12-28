//! `has_many_before_after_add_app` in the Spinel binary.

use super::has_many_before_after_add_app;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn the_callbacks_run_around_each_add() {
    let run = has_many_before_after_add_app::app().run_spinel_with_db(has_many_before_after_add_app::SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains(has_many_before_after_add_app::EXPECTED), "{}", run.stdout);
}
