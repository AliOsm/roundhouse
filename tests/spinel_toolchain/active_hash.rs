//! The native half of `emit_and_run::active_hash`.

use super::active_hash_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn rows_answer_as_the_gems_do_natively() {
    app().run_spin_test(TEST).assert_passes();
}
