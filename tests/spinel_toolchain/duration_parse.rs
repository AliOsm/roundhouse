//! Native Spinel half of `emit_and_run::duration_parse`.

use super::duration_parse_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn duration_parse_and_parsing_error_run_natively_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
