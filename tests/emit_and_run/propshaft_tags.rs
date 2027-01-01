//! The Ruby lane of `support/propshaft_tags_app.rs`.

use super::propshaft_tags_app::{TEST, app};

#[test]
fn propshaft_tags_as_propshaft_writes_them() {
    app().run_test(TEST).assert_passes();
}
