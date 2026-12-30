use super::macro_argument_block_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_macro_takes_a_value_worked_out_with_a_symbol_block() {
    app().run_test(TEST).assert_passes();
}

/// What is written there does not reach the macro as an ordinary argument.
#[test]
fn a_macro_given_a_block_or_a_splat_is_reported() {
    for call in [
        "jotted(&:to_s)",
        "jotted({ target: [:title].map(&:to_s) }, &:to_s)",
        "jotted(*[{ target: [\"title\"] }])",
        "jotted({ target: [:title].map(&NAMES) })",
    ] {
        let (_emitted, errors) = app()
            .write("app/models/book.rb", &format!("class Book < ApplicationRecord\n  include Jotted\n\n  NAMES = :to_s.to_proc\n\n  {call}\nend\n"))
            .emit(BuildTarget::Ruby);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("`jotted` declares on the class")),
            "{call}: {errors:?}"
        );
    }
}
