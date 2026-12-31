use super::haml_forms_app::{TEST, app};

#[test]
fn hamls_forms_answer_as_the_gem_does() {
    app().run_test(TEST).assert_passes();
}
