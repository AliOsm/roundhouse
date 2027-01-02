//! `superclass_constants_app` on CRuby.

use super::superclass_constants_app::{SCRIPT, app};
use roundhouse::project::BuildTarget;

#[test]
fn constants_read_through_superclass_read_as_it_does() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(
        run.stdout.contains("superclass constants OK"),
        "{}",
        run.stdout
    );
}

const EXTRA: &str =
    "module Extra\n  FIELDS = [:extra]\nend\n\nclass Grand\n  FIELDS = [:grand]\nend\n\n";
const CHILD: &str = "class Child < Parent\n  ALL = superclass::FIELDS + [:own]\nend\n";

/// Ruby reads the included module's, which comes before the grandparent's.
#[test]
fn a_constant_an_included_module_may_hold_stays_reported() {
    let source = format!("{EXTRA}class Parent < Grand\n  include Extra\nend\n\n{CHILD}");
    let (_tree, errors) = app()
        .write("app/services/child.rb", &source)
        .emit(BuildTarget::Ruby);
    assert!(
        errors.iter().any(|e| e.contains("const_get")),
        "{errors:#?}"
    );
}

/// An app's own `superclass` is the method called, inherited or from another opening of the class: Ruby reads
/// `[:extra, :own]` in both.
#[test]
fn a_superclass_method_the_app_defines_is_still_called() {
    let own = "  def self.superclass = Extra\n";
    for source in [
        format!("{EXTRA}class Parent < Grand\n{own}end\n\n{CHILD}"),
        format!("{EXTRA}class Parent < Grand\nend\n\nclass Child < Parent\n{own}end\n\n{CHILD}"),
    ] {
        let (tree, _errors) = app()
            .write("app/services/child.rb", &source)
            .emit(BuildTarget::Ruby);
        let child = std::fs::read_to_string(tree.join("app/models/child.rb")).expect("child");
        assert!(
            child.contains("superclass.const_get(:FIELDS)") || child.contains("superclass::FIELDS"),
            "{child}"
        );
        assert!(!child.contains("Grand::FIELDS"), "{child}");
    }
}
