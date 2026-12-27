//! Which of two modules' methods a plain class or a model answers with, and where a hook's def stands (#2278).
//!
//! The answers are CRuby 4.0.9's with ActiveSupport 8.1.4, for the same modules and classes. Controllers are in
//! `concern_include_order`.

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

fn label(text: &str) -> String {
    format!("  def label\n    \"{text}\"\n  end\n")
}

/// `self.included do` is `included do`: its def is the model's own, ahead of a later concern's.
#[test]
fn a_model_runs_a_self_included_block() {
    let concern = |name: &str, body: &str| format!("module {name}\n  extend ActiveSupport::Concern\n\n{body}end\n");
    emit_and_run::real_blog()
        .write("app/models/concerns/self_hook.rb", &concern("SelfHook", "  self.included do\n    def label\n      \"self\"\n    end\n  end\n"))
        .write("app/models/concerns/con_a.rb", &concern("ConA", &label("con a")))
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  include SelfHook\n  include ConA\n")
        .run_ruby("raise Article.new.label unless Article.new.label == \"self\"\n")
        .assert_passes();
}
