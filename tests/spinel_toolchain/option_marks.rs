//! The native half of `emit_and_run::option_marks`.

use super::option_marks_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_select_marks_what_its_choices_name_natively() {
    app().run_spin_test(TEST).assert_passes();
}
