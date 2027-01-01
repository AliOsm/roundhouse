use super::numbered_fields_for_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_name_that_ends_in_brackets_is_numbered_by_the_record() {
    app().run_test(TEST).assert_passes();
}

/// The partial is handed one name, and the builder and its fields have two.
#[test]
fn a_numbered_builder_handed_to_a_partial_is_reported() {
    let page = "<%= fields_for \"cards[]\", @cards.first do |f| %><%= render \"loans/card\", f: f %><% end %>";
    let (_emitted, errors) = app()
        .write("app/views/loans/new.html.erb", page)
        .write("app/views/loans/_card.html.erb", "<%= f.text_field :tag1 %>")
        .emit(BuildTarget::Spinel);
    assert!(errors.iter().any(|e| e.contains("fields_for")), "{errors:?}");
}
