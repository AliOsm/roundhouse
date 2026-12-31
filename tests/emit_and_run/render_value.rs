use super::render_value_app::{TEST, app};

/// Written before as a call to `render`, which no emitted view answers.
#[test]
fn a_records_partials_are_a_value() {
    app().run_test(TEST).assert_passes();
}
