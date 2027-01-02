//! `support/namespace_as_value_app.rs` on the Ruby target.

use super::namespace_as_value_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_module_of_classes_is_read_as_a_value() {
    app().run_test(TEST).assert_passes();
}

/// It answers what a Module does, and nothing else.
#[test]
fn a_call_no_module_answers_is_reported() {
    let (_emitted, errors) = app()
        .edit(
            "app/models/desk.rb",
            "    Press::Forms\n",
            "    Press::Forms.cut\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("cut")), "{errors:?}");
}
