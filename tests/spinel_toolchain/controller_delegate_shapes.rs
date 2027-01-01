//! `controller_delegate_shapes_app` on Spinel.

use super::controller_delegate_shapes_app::{SCRIPT, app, class_app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_controllers_delegate_is_called_in_every_shape_natively() {
    app()
        .run_spin_test("test/articles_controller_test.rb")
        .assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_classs_delegate_is_called_in_every_shape_natively() {
    let run = class_app().run_spinel(SCRIPT);
    run.assert_passes();
    assert!(
        run.stdout.contains("class delegate shapes OK"),
        "{}",
        run.stdout
    );
}
