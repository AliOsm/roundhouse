use super::helper_method_params_app::{TEST, app};

#[test]
fn a_view_reads_the_request_where_a_controller_declares_params_a_helper() {
    app().run_test(TEST).assert_passes();
}
