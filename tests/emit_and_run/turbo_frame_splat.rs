use super::turbo_frame_splat_app::{TEST, app};

/// Written before as a call no emitted view answers.
#[test]
fn a_frame_takes_splatted_attributes() {
    app().run_test(TEST).assert_passes();
}
