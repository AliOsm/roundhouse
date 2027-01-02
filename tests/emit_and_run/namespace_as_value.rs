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

/// A class the app adds to a gem's module says nothing of what else the module answers.
#[test]
fn a_gems_module_is_not_the_apps() {
    for spec in ["web-push (3.0.1)", "press (1.0)"] {
        let gem = spec.split(' ').next().unwrap();
        let module = if gem == "press" { "Press" } else { "WebPush" };
        let (_emitted, errors) = super::emit_and_run::real_blog()
            .write("Gemfile", &format!("source \"https://rubygems.org\"\ngem \"{gem}\"\n"))
            .write("Gemfile.lock", &format!("GEM\n  remote: https://rubygems.org/\n  specs:\n    {spec}\n\nDEPENDENCIES\n  {gem}\n"))
            .write(
                "app/models/desk.rb",
                &format!("class {module}::Paper\n  def send_off\n    {module}.payload_send(1)\n  end\nend\n\nclass Desk\nend\n"),
            )
            .emit(BuildTarget::Ruby);
        assert!(
            !errors.iter().any(|e| e.contains("no known method")),
            "{gem}: {errors:?}"
        );
    }
}
