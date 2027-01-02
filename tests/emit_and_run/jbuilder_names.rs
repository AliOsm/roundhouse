//! `support/jbuilder_names_app.rs` on the Ruby target.

use super::jbuilder_names_app::{TEST, app};

#[test]
fn names_counted_out_in_a_template_are_its_keys() {
    app().run_test(TEST).assert_passes();
}
