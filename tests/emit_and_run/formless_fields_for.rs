use super::formless_fields_for_app::{TEST, app};

#[test]
fn fields_for_outside_a_form_names_and_fills_its_fields() {
    app().run_test(TEST).assert_passes();
}

/// An option, and the page's variable a name alone reads, were a call no method answers, with nothing reported.
#[test]
fn what_it_does_not_write_is_reported() {
    for call in ["fields_for :card, @cards.first, index: 3", "fields_for :loan"] {
        let page = format!("<%= {call} do |f| %><%= f.text_field :id %><% end %><%= @loan.name %>");
        let (_emitted, errors) = app().write("app/views/loans/new.html.erb", &page).emit(roundhouse::project::BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("fields_for")), "{call}: {errors:?}");
    }
}
