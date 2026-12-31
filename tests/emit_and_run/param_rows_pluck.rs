use super::param_rows_pluck_app::{TEST, app};

#[test]
fn rows_of_a_request_are_plucked() {
    app().run_test(TEST).assert_passes();
}
