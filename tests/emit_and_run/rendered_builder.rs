use super::rendered_builder_app::{TEST, app};

#[test]
fn a_rendered_builder_shows_its_form() {
    app().run_test(TEST).assert_passes();
}
