//! `SerializableResource`'s `to_json`, `serializable_hash`, `root:` and
//! a resource kept in a local, against what active_model_serializers 0.10.16
//! answers.

use super::emit_and_run;
use super::serializable_resource_answers_app as answers;

#[test]
fn a_serializable_resource_answers_as_the_gem_does() {
    let run = answers::overlay().run_ruby(&format!("{}{}", answers::CHECK, answers::ASSERTIONS));
    run.assert_passes();
    assert!(run.stdout.contains("resource answers OK"), "stdout:\n{}\nstderr:\n{}", run.stdout, run.stderr);
}

/// Not every text: where no typed writer stands only the runtime encoder answers, which the strict targets lack.
#[test]
fn a_resources_text_is_written_or_an_error_off_the_ruby_family() {
    const SERIALIZER: &str = "class CardSerializer < ActiveModel::Serializer\n  attributes :id, :title\nend\n";
    const NESTED: &str = "class CardSerializer < ActiveModel::Serializer\n  attributes :id\n  attribute(:nested) { { at: object.created_at } }\nend\n";
    let app = |serializer: &str| {
        emit_and_run::real_blog().write("app/serializers/card_serializer.rb", serializer).edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord",
            "class Article < ApplicationRecord\n  def card_text\n    ActiveModelSerializers::SerializableResource.new(self, serializer: CardSerializer).to_json\n  end\n",
        )
    };
    for target in [roundhouse::project::BuildTarget::Python, roundhouse::project::BuildTarget::Rust, roundhouse::project::BuildTarget::Go] {
        let (_, errors) = app(SERIALIZER).emit(target);
        assert!(errors.is_empty(), "{target:?}: {errors:#?}");
        let (_, errors) = app(NESTED).emit(target);
        assert!(!errors.is_empty(), "{target:?} emits a text it can't write");
    }
}
