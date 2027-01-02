//! The native half of `emit_and_run::inherited_action`.

use super::inherited_action_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_action_of_an_unrouted_base_renders_for_its_subclasses_natively() {
    app().run_spin_test(TEST).assert_passes();
}
