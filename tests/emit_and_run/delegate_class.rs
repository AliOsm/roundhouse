//! `delegate_class_app` on CRuby, and the targets that cannot make the class.

use super::delegate_class_app::app;
use roundhouse::project::BuildTarget;

#[test]
fn a_class_made_by_delegate_class_sends_on_what_it_does_not_define() {
    app().run_test("test/models/card_test.rb").assert_passes();
}

#[test]
fn a_target_that_does_not_make_the_class_reports_it() {
    for target in [BuildTarget::Spinel, BuildTarget::Typescript] {
        let (_, errors) = app().emit(target);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("`BookList` inherits from `DelegateClass(::Array)`")),
            "{target:?}: {errors:#?}"
        );
    }
}

#[test]
fn a_refusal_that_ends_the_emit_does_not_hide_it() {
    // Not the overlay's emit: it panics on a refusal of the whole target.
    let tree = [
        ("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n"),
        ("config/routes.rb", "Rails.application.routes.draw do\nend\n"),
        ("app/services/book_list.rb", "class BookList < DelegateClass(::Array)\nend\n"),
        ("app/services/shelf_limit.rb", "SHELF_LIMIT = 3\n"),
    ]
    .map(|(path, source)| (std::path::PathBuf::from(path), source.as_bytes().to_vec()));
    let mut app = roundhouse::ingest::ingest_app_from_tree(tree.into_iter().collect()).expect("ingest");
    roundhouse::session::analyze_and_lower_for(&mut app, BuildTarget::Rust);
    let (files, found) = roundhouse::emit::diagnostics::scope(|| {
        roundhouse::project::target_files(&app, std::path::Path::new("fixtures/tiny-blog"), BuildTarget::Rust)
    });
    assert!(files.is_err(), "nothing ended the emit");
    assert!(found.iter().any(|d| d.message.contains("`BookList` inherits from")), "{found:#?}");
}

#[test]
fn a_class_nothing_defines_is_reported() {
    // Without a lockfile any gem may define it, and nothing is reported.
    let (_, errors) = app()
        .write("Gemfile.lock", "GEM\n  remote: https://rubygems.org/\n  specs:\n    rails (8.1.4)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  rails\n")
        .write(
            "app/services/lost.rb",
            "class Lost < DelegateClass(Elsewhere)\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("`Lost` inherits from `Elsewhere`")),
        "{errors:#?}"
    );
}
