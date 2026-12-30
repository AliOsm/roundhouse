use super::untyped_test_helper_app::{TEST, app};

#[test]
fn a_tests_helper_answers_what_its_body_does() {
    app().run_test(TEST).assert_passes();
}
