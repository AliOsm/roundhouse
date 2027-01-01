//! `helper_form_record_app` on CRuby.

use super::helper_form_record_app::app;

#[test]
fn a_form_reads_the_record_a_helper_method_answers() {
    app()
        .run_test("test/controllers/desks_controller_test.rb")
        .assert_passes();
}
