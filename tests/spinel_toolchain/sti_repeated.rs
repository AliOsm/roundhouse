//! The native half of `emit_and_run::sti_repeated`.

use super::sti_repeated_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_association_written_again_adds_its_check_alone_natively() {
    app().run_spin_test(TEST).assert_passes();
}
