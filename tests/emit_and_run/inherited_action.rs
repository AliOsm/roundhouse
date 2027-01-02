//! `support/inherited_action_app.rs` on the Ruby target.

use super::inherited_action_app::{TEST, app};

#[test]
fn an_action_of_an_unrouted_base_renders_for_its_subclasses() {
    app().run_test(TEST).assert_passes();
}
