//! A model that includes one of the app's modules has its methods on every strict target (#1908), and what no copy of a
//! method can answer is an error of the emit.

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;
#[path = "support/module_methods_app.rs"]
mod module_methods_app;

use roundhouse::project::BuildTarget;

const TARGETS: &[BuildTarget] = &[
    BuildTarget::Rust,
    BuildTarget::Typescript,
    BuildTarget::Go,
    BuildTarget::Python,
    BuildTarget::Crystal,
    BuildTarget::Elixir,
    BuildTarget::Kotlin,
    BuildTarget::Swift,
    BuildTarget::CSharp,
];

#[test]
fn every_strict_target_takes_the_methods_of_a_models_modules() {
    for &target in TARGETS {
        let (_, errors) = module_methods_app::app().emit(target);
        assert!(errors.is_empty(), "{target:?}: {errors:?}");
    }
}

#[test]
fn what_a_copy_cannot_answer_is_refused() {
    for &target in TARGETS {
        for (words, app) in module_methods_app::refused() {
            let (_, errors) = app.emit(target);
            assert!(errors.iter().any(|e| e.contains(words)), "{target:?}, {words}: {errors:?}");
        }
    }
}

/// The Ruby family keeps the `include`, and Ruby finds the method.
#[test]
fn the_ruby_target_runs_the_same_model_through_its_include() {
    let (emitted, _) = module_methods_app::ruby_app().emit(BuildTarget::Ruby);
    let model = std::fs::read_to_string(emitted.join("app/models/article.rb")).expect("the emitted model");
    assert!(model.contains("include Labelled") && !model.contains("def label"), "{model}");
    module_methods_app::ruby_app().run_test("test/models/article_test.rb").assert_passes();
}
