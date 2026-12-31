//! The native half of `emit_and_run::concern_block_variables`.

use super::concern_block_variables_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_included_block_reads_what_the_concern_writes_natively() {
    app().run_spin_test(TEST).assert_passes();
}
