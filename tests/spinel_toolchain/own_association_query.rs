//! The native half of `emit_and_run::own_association_query`.

use super::own_association_query_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_query_on_its_own_association_is_handed_on_natively() {
    app().run_spin_test(TEST).assert_passes();
}
