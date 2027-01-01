//! `reopened_mixins_app` on CRuby.

use super::reopened_mixins_app::app;

#[test]
fn a_class_opened_twice_with_a_module_each_is_constructed_by_keywords() {
    app().run_test("test/models/room_test.rb").assert_passes();
}
