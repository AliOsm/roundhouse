use super::marked_labels_app::{TEST, app};

#[test]
fn marked_text_is_shown_as_it_is() {
    app().run_test(TEST).assert_passes();
}
