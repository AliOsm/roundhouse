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

/// What one written-out Hash would answer wrongly stays reported.
#[test]
fn a_partial_whose_hash_is_not_the_one_passed_leaves_it_reported() {
    let books = "app/views/books/index.html.erb";
    let badge = "app/views/books/_badge.html.erb";
    let call = "<%= render \"badge\", wide: true, book: @books.first %>";
    let of = |file: &str, from: &str, to: &str| {
        let (_, errors) = app().edit(file, from, to).emit(BuildTarget::Ruby);
        assert!(
            errors.iter().any(|e| e.contains("`local_assigns`")),
            "{to}: {errors:#?}"
        );
    };
    of(badge, "<em>", "<em><% local_assigns.delete(:wide) %>");
    of(badge, "<em>", "<em><% local_assigns[:wide] = 2 %>");
    of(
        badge,
        "<em>",
        "<em><% given = local_assigns %><% given.delete(:wide) %>",
    );
    of(
        "app/controllers/books_controller.rb",
        "  def index",
        "  def self.shown(book) = render(partial: \"badge\", locals: { book: book, note: \"x\" })\n\n  def index",
    );
    for hook in [
        "  after_create_commit -> { broadcast_append_to \"books\", partial: \"books/badge\", locals: { book: self, note: \"x\" } }\n",
        "  def shown = ApplicationController.render(partial: \"badge\", locals: { book: self, note: \"x\" })\n",
    ] {
        of("app/models/book.rb", "end\n", &format!("{hook}end\n"));
    }
    let (_, errors) = app()
        .write(
            "app/views/books/index.json.jbuilder",
            "json.partial! \"books/badge\", wide: true, book: @books.first, note: \"x\"\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        errors.iter().any(|e| e.contains("`local_assigns`")),
        "jbuilder: {errors:#?}"
    );
    for more in [
        "<%= render \"badge\", book: @books.first, wide: true %>",
        "<%= render partial: \"books/ba#{@books.size}\", locals: { book: @books.first } %>",
        "<%= render \"books/#{@books.size}\", book: @books.first %>",
        "<%= render \"#{@books.size}ge\", book: @books.first %>",
        "<%= render partial: \"books/span\", locals: { note: \"a\" }, layout: \"books/ba#{@books.size}\" %>",
    ] {
        of(books, call, &format!("{call}\n{more}"));
    }
}

/// A name built at run time that cannot come out as this partial's says nothing of it.
#[test]
fn a_computed_name_that_cannot_be_this_partial_leaves_it_readable() {
    let (_, errors) = app()
        .edit(
            "app/views/books/index.html.erb",
            "<%= render \"span\", note: \"open\" %>",
            "<%= render partial: \"books/sp#{@books.size}\", locals: { note: \"a\" } %>",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        !errors.iter().any(|e| e.contains("`local_assigns`")),
        "{errors:#?}"
    );
}
