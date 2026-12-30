//! The native half of `emit_and_run::macro_argument_block`.

use super::macro_argument_block_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_macro_takes_a_value_worked_out_with_a_symbol_block_natively() {
    app().run_spin_test(TEST).assert_passes();
}
