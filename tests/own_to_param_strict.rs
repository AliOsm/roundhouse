//! The URLs of a model that writes its own `to_param` (#1907): the emit of every strict target, and the same app's
//! tests on the Ruby target.

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;
#[path = "support/own_to_param_app.rs"]
mod own_to_param_app;

use roundhouse::project::BuildTarget;

#[test]
fn every_strict_target_emits_the_app() {
    use BuildTarget::*;
    for target in [Rust, Typescript, Go, Python, Crystal, Elixir, Kotlin, Swift, CSharp] {
        let (_, errors) = own_to_param_app::app().emit(target);
        assert!(errors.is_empty(), "{target:?}: {errors:?}");
    }
}

/// `button_to "D", [comment.article, comment]` filled the parent's segment with `comment.article_id`.
#[test]
fn the_ruby_target_fills_a_nested_url_with_to_param() {
    own_to_param_app::app()
        .run_tests(&[
            "test/controllers/probes_controller_test.rb",
            "test/controllers/articles_controller_test.rb",
            "test/controllers/comments_controller_test.rb",
        ])
        .assert_passes();
}

/// `def to_param; title; end` over a nullable column: Rust's, Kotlin's, Crystal's and Swift's String holds no nil.
#[test]
fn a_nilable_to_param_is_refused_where_a_string_holds_no_nil() {
    use BuildTarget::*;
    for target in [Rust, Typescript, Go, Python, Crystal, Elixir, Kotlin, Swift, CSharp] {
        let (_, errors) = own_to_param_app::app().edit("app/models/article.rb", "    \"s-#{id}\"\n", "    title\n").emit(target);
        let refused = errors.iter().any(|e| e.contains("`Article#to_param` may answer nil"));
        assert_eq!(refused, matches!(target, Rust | Kotlin | Crystal | Swift), "{target:?}: {errors:?}");
    }
}

/// The model lowering gives every model a `to_param` that answers the id, which stood ahead of the inherited one.
#[test]
fn an_inherited_to_param_fills_the_segment() {
    let (emitted, errors) = own_to_param_app::app()
        .edit("app/models/article.rb", "  def to_param\n    \"s-#{id}\"\n  end\n\n", "")
        .edit("app/models/application_record.rb", "  primary_abstract_class\n", "  primary_abstract_class\n\n  def to_param\n    \"s-#{id}\"\n  end\n")
        .emit(BuildTarget::Go);
    assert!(errors.is_empty(), "{errors:?}");
    let controller = std::fs::read_to_string(emitted.join("app/v2/probes_controller.go")).expect("the emitted controller");
    assert!(controller.contains("RouteHelpers_article_path(self.Article.ToParam())"), "{controller}");
    let model = std::fs::read_to_string(emitted.join("app/v2/article.go")).expect("the emitted model");
    assert!(model.contains("Sprintf(\"s-%v\", self.ID)"), "{model}");
}
