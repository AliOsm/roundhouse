//! `support/has_many_waiting_records_app.rs` on Spinel, in one program: each of its scripts alone would build the same app again.

use super::has_many_waiting_records_app::{BLOCKS, COUNTED, FOUND, JOINED, KEYED, PENDING, WAITING, app, passes};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_list_with_a_waiting_record_is_written_as_rails_writes_it_natively() {
    passes(app().run_spinel_with_db(&[WAITING, FOUND, JOINED, COUNTED, KEYED, BLOCKS, PENDING].concat()));
}
