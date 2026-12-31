use super::option_marks_app::{TEST, app};

#[test]
fn a_select_marks_what_its_choices_name() {
    app().run_test(TEST).assert_passes();
}
