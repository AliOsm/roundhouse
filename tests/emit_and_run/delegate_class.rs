//! `delegate_class_app` on CRuby, and the targets that cannot make the class.

use super::delegate_class_app::app;
use roundhouse::project::BuildTarget;

#[test]
fn a_class_made_by_delegate_class_sends_on_what_it_does_not_define() {
    app().run_test("test/models/card_test.rb").assert_passes();
}

#[test]
fn another_target_reports_it() {
    let (_, errors) = app().emit(BuildTarget::Typescript);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("`BookList` inherits from `DelegateClass(::Array)`")),
        "{errors:#?}"
    );
}

#[test]
fn a_class_nothing_defines_is_reported() {
    let (_, errors) = app()
        .write(
            "app/services/lost.rb",
            "class Lost < DelegateClass(Elsewhere)\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("`Lost` inherits from `Elsewhere`")),
        "{errors:#?}"
    );
}
