//! The Spinel lane of `emit_and_run::constantize_anywhere`.

use super::constantize_anywhere_app::{LOANS, TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_class_the_request_names_answers_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_class_a_column_names_answers_on_spinel() {
    app().run_spin_test(LOANS).assert_passes();
}
