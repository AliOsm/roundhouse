//! `support/has_many_through_writes_app.rs` on Spinel.

use super::has_many_through_writes_app::{ASSIGNED, COUNTED, KEPT, PUSHED, STARTED, TAKEN, app, passes};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_record_pushed_onto_a_joined_list_is_saved_with_its_row_natively() {
    passes(app().run_spinel_with_db(PUSHED));
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_record_taken_off_a_joined_list_stays_and_its_row_goes_natively() {
    passes(app().run_spinel_with_db(TAKEN));
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn assigning_a_joined_list_writes_what_changes_natively() {
    passes(app().run_spinel_with_db(ASSIGNED));
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_record_started_on_a_joined_list_is_saved_with_its_owner_natively() {
    passes(app().run_spinel_with_db(STARTED));
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_new_owner_s_records_keep_their_rows_natively() {
    passes(app().run_spinel_with_db(KEPT));
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn the_counters_of_a_join_follow_its_rows_natively() {
    passes(app().run_spinel_with_db(COUNTED));
}
