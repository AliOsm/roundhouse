//! `local_assigns` used whole, as the Hash of what the render passed.

use super::local_assigns_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_partial_hands_on_the_locals_it_was_given() {
    app().run_test(TEST).assert_passes();
}

/// Two renders passing different locals have no one Hash to write out: still reported, not guessed.
#[test]
fn renders_that_pass_different_locals_leave_it_reported() {
    let (_, errors) = app()
        .write(
            "app/views/books/_span.html.erb",
            "<p><%= local_assigns.size %></p>\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        errors.iter().any(|e| e.contains("`local_assigns`")),
        "{errors:#?}"
    );
}

/// A partial named only at run time may be any of them.
#[test]
fn a_render_of_a_computed_partial_leaves_it_reported() {
    let (_, errors) = app()
        .edit(
            "app/controllers/books_controller.rb",
            "    @books =",
            "    @wanted = \"books/title\"\n    @books =",
        )
        .edit(
            "app/views/books/index.html.erb",
            "<%= render \"span\", note: \"open\" %>",
            "<%= render partial: @wanted, locals: { book: @books.first } %>",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        errors.iter().any(|e| e.contains("`local_assigns`")),
        "{errors:#?}"
    );
}
