//! The Spinel lane of `emit_and_run::importmap_map`.

use super::importmap_map_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_import_map_built_at_run_time_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
