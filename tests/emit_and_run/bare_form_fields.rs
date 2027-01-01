use super::bare_form_fields_app::{TEST, app};

#[test]
fn a_field_with_no_builder_reads_the_pages_record() {
    app().run_test(TEST).assert_passes();
}

/// The app's own `fields_for` is not what Rails' bare field calls.
#[test]
fn a_field_beside_an_apps_own_fields_for_is_left_alone() {
    let run = app()
        .write("app/helpers/application_helper.rb", "module ApplicationHelper\n  def fields_for(*names) = names.join(\",\")\nend\n")
        .run_ruby("puts 1\n");
    assert!(run.errors.iter().any(|e| e.contains("text_field")), "{:#?}", run.errors);
}
