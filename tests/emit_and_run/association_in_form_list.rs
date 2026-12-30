use super::association_in_form_list_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_parent_reached_through_an_association_names_the_url() {
    app().run_test(TEST).assert_passes();
}

/// Left to the plain record, the form asked the list itself for `persisted?`.
#[test]
fn a_list_with_an_element_of_no_known_model_is_reported() {
    let page = "<%= form_with model: [\"admin\", @card] do |f| %><%= f.text_field :tag1 %><% end %>";
    let (_emitted, errors) = app().write("app/views/loans/new.html.erb", page).emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("form record list")), "{errors:?}");
}
