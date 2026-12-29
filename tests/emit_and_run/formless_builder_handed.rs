use super::formless_builder_handed_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_builder_outside_a_form_reaches_the_partials_it_is_handed_to() {
    app().run_test(TEST).assert_passes();
    let (_emitted, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:?}");
}

/// The partial's fields are written once, for a record: Rails writes them for nil too, without values.
#[test]
fn a_nil_record_handed_on_raises_and_says_why() {
    let page = "<%= fields_for :spare, Card.find_by(tag1: \"none\") do |f| %><%= render \"loans/card\", f: f, title: \"T\" %><% end %>";
    let test = "require \"test_helper\"\n\nclass LoansControllerTest < ActionDispatch::IntegrationTest\n  test \"nil\" do\n    error = assert_raises(StandardError) { get \"/loans/new\" }\n    assert_includes error.message, \"needs a record and got nil\"\n  end\nend\n";
    app().write("app/views/loans/new.html.erb", page).write(TEST, test).run_test(TEST).assert_passes();
}

/// The builder is typed, so a method it has no lowering for is reported, as a form's is.
#[test]
fn a_method_with_no_lowering_is_reported() {
    let page = "<%= fields_for :card, @card do |f| %><%= f.date_select :late %><% end %>";
    let (_emitted, errors) = app().write("app/views/loans/new.html.erb", page).emit(BuildTarget::Spinel);
    assert!(errors.iter().any(|e| e.contains("date_select")), "{errors:?}");
}
