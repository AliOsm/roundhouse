use super::nested_save_retry_app::{TEST, app};

#[test]
fn a_child_whose_save_raised_is_saved_with_the_next() {
    app().run_test(TEST).assert_passes();
}
