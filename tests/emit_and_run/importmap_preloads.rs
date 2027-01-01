//! The Ruby lane of `support/importmap_preloads_app.rs`.

use super::importmap_preloads_app::{TEST, app};

#[test]
fn each_entry_point_preloads_its_own_pins() {
    app().run_test(TEST).assert_passes();
}
