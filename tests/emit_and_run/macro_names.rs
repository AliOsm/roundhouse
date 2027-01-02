//! `macro_names_app` on CRuby.

use super::macro_names_app::{SCRIPT, app};

#[test]
fn a_macro_naming_by_addition_and_answering_its_name_expands() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("macro names OK"), "{}", run.stdout);
}

#[test]
fn a_name_added_to_what_only_running_knows_is_still_reported() {
    let errors = app()
        .edit("app/services/desk.rb", "aname = name + '='", "aname = name + ENV.fetch(\"DESK_SUFFIX\", \"=\")")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("a defined name is known only when it runs")), "{errors:#?}");
}
