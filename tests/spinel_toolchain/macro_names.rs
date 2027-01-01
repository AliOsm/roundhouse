//! The native half of `emit_and_run::macro_names`.

use super::macro_names_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_macro_naming_by_addition_and_answering_its_name_runs_natively() {
    let run = app().run_spinel(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("macro names OK"), "{}", run.stdout);
}
