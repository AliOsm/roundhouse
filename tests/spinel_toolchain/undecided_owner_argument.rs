//! The native half of `emit_and_run::undecided_owner_argument`.

use super::undecided_owner_argument_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_query_on_one_of_two_owners_is_passed_as_a_relation_natively() {
    app().run_spin_test(TEST).assert_passes();
}
