//! `constantize` on a name only the run knows, in a controller, a model and a helper: check called it a method
//! String lacks, though every target that can look a class up by name already did.

use super::constantize_anywhere_app::{LOANS, TEST, app};
use super::emit_and_run::empty_app;
use roundhouse::project::BuildTarget;

#[test]
fn a_class_named_at_run_time_answers_as_in_rails() {
    app().run_tests(&[TEST, LOANS]).assert_passes();
}

/// Not a silent pass: a target with no lookup by name says so.
#[test]
fn a_target_without_the_lookup_reports_the_call() {
    let (_, errors) = app().emit(BuildTarget::Rust);
    assert!(
        errors.iter().any(|e| e.contains("constantize")),
        "{errors:#?}"
    );
}

/// A name put together with `+` fits the classes the same text interpolated would.
#[test]
fn a_concatenated_name_keeps_the_classes_it_fits() {
    let (emitted, errors) = empty_app()
        .write("app/models/fee.rb", "module Fee\nend\n")
        .write("app/models/fee/daily.rb", "class Fee::Daily\nend\n")
        .write("app/models/fee_lookup.rb", "class FeeLookup\n  def initialize(kind)\n    @kind = kind\n  end\n\n  def klass\n    (\"Fee::\" + @kind).constantize\n  end\nend\n")
        .emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:#?}");
    let sig = std::fs::read_to_string(emitted.join("sig/app/models/fee_lookup.rbs")).unwrap();
    assert!(
        sig.contains("def klass: () -> singleton(Fee::Daily)"),
        "{sig}"
    );
}
