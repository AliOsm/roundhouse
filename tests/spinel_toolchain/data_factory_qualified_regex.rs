//! Native Spinel twin of the qualified `Regexp` constant test in
//! `tests/emit_and_run/data_factory_qualified_constant.rs`.

use super::data_factory_qualified_regex_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_qualified_regex_constant_on_a_data_factory_runs_natively_on_spinel() {
    let run = app().run_spinel_slim(&[], SCRIPT);
    run.assert_passes();
    assert!(
        run.stdout.contains("qualified regex constant passed"),
        "{}",
        run.stdout
    );
}
