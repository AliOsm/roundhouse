//! `support/builder_computed_partial_app.rs` on the Ruby target.

use super::builder_computed_partial_app::{TEST, app};

#[test]
fn a_partial_named_at_run_time_is_handed_the_builder() {
    app().run_test(TEST).assert_passes();
}
