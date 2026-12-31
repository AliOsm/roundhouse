//! The native half of `emit_and_run::scoped_groups`.

use super::scoped_groups_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_scope_keeps_the_groups_natively() {
    app().run_spin_test(TEST).assert_passes();
}
