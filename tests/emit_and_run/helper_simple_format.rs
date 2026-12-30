use super::helper_simple_format_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_helper_formats_a_text() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn it_is_reported_where_no_sanitizer_answers() {
    let refused = |target: BuildTarget| {
        let (_emitted, errors) = app().emit(target);
        errors
            .iter()
            .filter(|e| e.contains("simple_format"))
            .count()
    };
    assert_eq!(refused(BuildTarget::Spinel), 0);
    assert_eq!(refused(BuildTarget::Rust), 3);
}

/// Options that are not read, and an app whose own `sanitize` Rails would call.
#[test]
fn a_form_that_is_not_read_is_reported() {
    for body in [
        "  def summary(text) = simple_format(text, {}, sanitize_options: { tags: [] })\n",
        "  def summary(text) = simple_format(text, {}, sanitize: text.nil?)\n",
        "  def summary(text) = simple_format(text)\n\n  def sanitize(text, options = {}) = text\n",
    ] {
        let (_emitted, errors) = app()
            .write("lib/formatting.rb", "module Formatting\n  def boxed(text) = text\nend\n")
            .write("app/helpers/application_helper.rb", &format!("module ApplicationHelper\n  include Formatting\n\n{body}\n  def label(text) = text\nend\n"))
            .emit(BuildTarget::Spinel);
        assert!(
            errors.iter().any(|e| e.contains("simple_format")),
            "{body}: {errors:?}"
        );
    }
}
