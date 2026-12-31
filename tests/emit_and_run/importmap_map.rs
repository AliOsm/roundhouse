//! The Ruby lane of `support/importmap_map_app.rs`.

use super::importmap_map_app::{TEST, app};

#[test]
fn an_import_map_built_at_run_time() {
    app().run_test(TEST).assert_passes();
}
