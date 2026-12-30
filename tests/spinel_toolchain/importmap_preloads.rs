//! The Spinel lane of `emit_and_run::importmap_preloads`.

use super::importmap_preloads_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn each_entry_point_preloads_its_own_pins_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
