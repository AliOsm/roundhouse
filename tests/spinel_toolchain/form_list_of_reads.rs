//! The native half of `emit_and_run::form_list_of_reads`.

use super::form_list_of_reads_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_list_naming_a_read_chain_reaches_the_partials_form_natively() {
    app().run_spin_test(TEST).assert_passes();
}
