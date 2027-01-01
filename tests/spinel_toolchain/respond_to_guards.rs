//! The native half of `emit_and_run::respond_to_guards`.

use super::respond_to_guards_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_call_past_its_respond_to_guard_runs_natively() {
    app().run_spinel(SCRIPT).assert_passes();
}
