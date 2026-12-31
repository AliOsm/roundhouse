//! `class_comparison_app` on CRuby.

use super::class_comparison_app::app;

#[test]
fn a_compared_class_says_what_a_value_is() {
    app()
        .run_test("test/controllers/loans_controller_test.rb")
        .assert_passes();
}
