//! `support/partial_prefixes_app.rs` on the Ruby target.

use super::partial_prefixes_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_name_without_a_directory_is_looked_up_for_the_controller() {
    app().run_test(TEST).assert_passes();
}

/// `BooksController` finds its own, and `RoomsController` another.
#[test]
fn a_name_each_controller_finds_elsewhere_is_reported() {
    let (_emitted, errors) = app()
        .write("app/views/books/_badge.html.erb", "book\n")
        .write(
            "app/views/books/index.html.erb",
            "<%= render \"desks/card\" %>\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("`books/badge`, `rooms/badge`")),
        "{errors:?}"
    );
}
