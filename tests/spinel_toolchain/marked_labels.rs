//! The native half of `emit_and_run::marked_labels`.

use super::marked_labels_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn marked_text_is_shown_as_it_is_natively() {
    app().run_spin_test(TEST).assert_passes();
}
