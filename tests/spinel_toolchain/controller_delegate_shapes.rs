//! `controller_delegate_shapes_app` on Spinel.

use super::controller_delegate_shapes_app::app;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_controllers_delegate_is_called_in_every_shape_natively() {
    app()
        .run_spin_test("test/articles_controller_test.rb")
        .assert_passes();
}
