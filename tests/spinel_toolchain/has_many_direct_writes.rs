//! `support/has_many_direct_writes_app.rs` on Spinel.

use super::has_many_direct_writes_app::{
    BEGUN, CREATED, KEYED, NATIVE_WAYS, OLDER, OWNED, PUSHED, STARTED, TAKEN, UNKEYED, app, creating_app, older_app, passes, tabbed_app,
};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn records_added_under_each_name_are_saved_with_their_owners_key_natively() {
    passes(app().run_spinel_with_db(PUSHED));
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn records_taken_off_go_as_the_dependent_option_says_natively() {
    passes(app().run_spinel_with_db(TAKEN));
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_record_started_from_the_list_or_a_part_of_it_is_saved_with_its_owner_natively() {
    passes(app().run_spinel_with_db(STARTED));
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_list_keyed_by_another_column_writes_that_column_natively() {
    passes(app().run_spinel_with_db(KEYED));
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_list_of_an_owner_without_its_key_takes_no_row_natively() {
    passes(tabbed_app().run_spinel_with_db(UNKEYED));
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_record_begun_on_a_list_knows_its_owner_natively() {
    passes(app().run_spinel_with_db(BEGUN));
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_record_made_on_a_list_is_its_owners_whatever_key_it_is_given_natively() {
    passes(app().run_spinel_with_db(&format!("{NATIVE_WAYS}{OWNED}")));
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_record_created_on_a_list_that_holds_none_is_its_owners_natively() {
    passes(creating_app().run_spinel_with_db(CREATED));
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_record_of_a_scoped_list_has_no_owner_to_save_before_rails_7_defaults_natively() {
    passes(older_app().run_spinel_with_db(&format!("{NATIVE_WAYS}{OLDER}")));
}
