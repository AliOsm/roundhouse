//! The native half of `emit_and_run::owner_create`.

use super::owner_create_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_test_creates_through_its_owner_natively() {
    app().run_spin_test(TEST).assert_passes();
}
