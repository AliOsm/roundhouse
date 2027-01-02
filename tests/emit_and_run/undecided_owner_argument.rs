//! `support/undecided_owner_argument_app.rs` on the Ruby target.

use super::undecided_owner_argument_app::{TEST, app};

#[test]
fn a_query_on_one_of_two_owners_is_passed_as_a_relation() {
    app().run_test(TEST).assert_passes();
}
