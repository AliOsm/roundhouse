//! The Spinel lane of `emit_and_run::controller_reader_overrides`.

use super::controller_reader_overrides_app::{NAME_ANSWERS, NAME_SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_controllers_own_readers_are_kept_on_spinel() {
    let run = app().run_spinel_with_db(NAME_SCRIPT);
    run.assert_passes();
    assert_eq!(run.stdout.trim_end(), NAME_ANSWERS, "{}", run.stdout);
}
