//! `support/form_list_of_reads_app.rs` on the Ruby target.

use super::form_list_of_reads_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_list_naming_a_read_chain_reaches_the_partials_form() {
    app().run_test(TEST).assert_passes();
}

fn reported(app: super::emit_and_run::Overlay) {
    let (_emitted, errors) = app.emit(BuildTarget::Ruby);
    assert!(
        errors.iter().any(|e| e.contains("form record list")),
        "{errors:?}"
    );
}

/// The partial's copy would read the list's element where the partial reads a helper.
#[test]
fn an_element_named_as_a_helper_the_partial_reads_is_reported() {
    reported(
        app()
            .write(
                "app/helpers/cards_helper.rb",
                "module CardsHelper\n  def card\n    \"helper\"\n  end\nend\n",
            )
            .edit(
                "app/views/shared/_form.html.erb",
                "<%= form_with",
                "<p><%= card %></p>\n<%= form_with",
            ),
    );
}

/// A record renders the partial of its own class, which a copy would leave without one.
#[test]
fn a_partial_a_new_record_renders_is_reported() {
    reported(
        app()
            .write("app/views/cards/_card.html.erb", "<%= form_with model: model, url: url do |f| %>\n  <%= f.text_field :label %>\n<% end %>\n")
            .write("app/views/cards/edit.html.erb", "<%= render \"cards/card\", model: [@card], url: \"/own\" %>\n")
            .write("app/views/cards/show.html.erb", "<%= render Card.new(label: \"x\") %>\n"),
    );
}

/// Neither is hidden by the copy: a call written `card()`, and the record's own partial beside one only named alike.
#[test]
fn a_call_and_another_directorys_partial_stay() {
    let helper = "module CardsHelper\n  def card\n    \"helper\"\n  end\nend\n";
    let form =
        "<%= form_with model: model, url: url do |f| %>\n  <%= f.text_field :label %>\n<% end %>\n";
    for changed in [
        app().write("app/helpers/cards_helper.rb", helper).edit(
            "app/views/shared/_form.html.erb",
            "<%= form_with",
            "<p><%= card() %></p>\n<%= form_with",
        ),
        app()
            .write("app/views/desk/_card.html.erb", form)
            .write("app/views/cards/_card.html.erb", "<i>card</i>\n")
            .write(
                "app/views/cards/edit.html.erb",
                "<%= render \"desk/card\", model: [@card], url: \"/own\" %>\n",
            )
            .write("app/views/cards/show.html.erb", "<%= render Card.new %>\n"),
    ] {
        let (_emitted, errors) = changed.emit(BuildTarget::Ruby);
        assert!(errors.is_empty(), "{errors:?}");
    }
}
