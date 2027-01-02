//! `support/form_list_of_reads_app.rs` on the Ruby target.

use super::form_list_of_reads_app::{TEST, app};

#[test]
fn a_list_naming_a_read_chain_reaches_the_partials_form() {
    app().run_test(TEST).assert_passes();
}
