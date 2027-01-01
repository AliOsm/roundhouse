//! The Spinel lane of `emit_and_run::propshaft_tags`.

use super::propshaft_tags_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn propshaft_tags_as_propshaft_writes_them_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
