//! `respond_to_guards_app` on CRuby, and what stays reported.

use super::respond_to_guards_app::{SCRIPT, app};

#[test]
fn a_call_past_its_respond_to_guard_runs() {
    app().run_ruby(SCRIPT).assert_passes();
}

/// Not where the guard answered no, nor for another method than the one asked about.
#[test]
fn a_call_the_guard_says_nothing_of_is_reported() {
    for body in [
        "e.respond_to?(:response) || e.response",
        "e.respond_to?(:reply) ? nil : e.reply",
    ] {
        let rescued = format!(
            "class Article < ApplicationRecord\n  def self.seat\n    raise \"busy\"\n  rescue StandardError => e\n    {body}\n  end\n"
        );
        let (_tree, errors) = super::emit_and_run::real_blog()
            .edit(
                "app/models/article.rb",
                "class Article < ApplicationRecord\n",
                &rescued,
            )
            .emit(roundhouse::project::BuildTarget::Ruby);
        assert!(
            errors.iter().any(|e| e.contains("on StandardError")),
            "{body}: {errors:?}"
        );
    }
}
