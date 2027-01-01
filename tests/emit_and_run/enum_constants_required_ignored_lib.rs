use super::emit_and_run;

const LANGUAGES: &str = r#"module Domain
  module Languages
    VALUES = %w[en es fr].freeze
  end
end
"#;

const PRODUCERS: &str = r#"module Domain
  module Producers
    VALUES = %w[alpha beta].freeze
  end
end
"#;

#[test]
fn model_required_ignored_lib_constants_fold_and_run_on_real_blog() {
    emit_and_run::real_blog()
        .edit(
            "config/application.rb",
            "    config.autoload_lib(ignore: %w[assets tasks])\n",
            "    config.autoload_lib(ignore: %w[assets tasks domain])\n",
        )
        .edit(
            "db/schema.rb",
            "    t.string \"title\"\n    t.text \"body\"\n",
            "    t.string \"title\"\n    t.text \"body\"\n    t.string \"language\"\n    t.string \"producer\"\n",
        )
        .write("lib/domain/languages.rb", LANGUAGES)
        .write("lib/domain/producers.rb", PRODUCERS)
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "require Rails.root.join(\"lib/domain/languages\")\nrequire \"domain/producers\"\n\nclass Article < ApplicationRecord\n  validates :language, inclusion: { in: Domain::Languages::VALUES }\n  enum :producer, Domain::Producers::VALUES.index_with(&:itself)\n\n",
        )
        .run_ruby(
            r#"
Article.delete_all
a = Article.create!(title: "Hello", body: "Long enough body text", language: "en", producer: "alpha")
raise "expected valid" unless a.valid?
raise "expected alpha?" unless a.alpha? && !a.beta?
raise "expected alpha scope" unless Article.alpha.count == 1 && Article.beta.count == 0
a.beta!
raise "expected beta!" unless a.reload.beta? && Article.beta.count == 1
bad = Article.new(title: "Hello", body: "Long enough body text", language: "de", producer: "alpha")
raise "expected invalid language" if bad.valid?
"#,
        )
        .assert_passes();
}

#[test]
fn controller_only_ignored_lib_mutation_uses_live_list_on_real_blog() {
    let run = emit_and_run::real_blog()
        .edit(
            "config/application.rb",
            "    config.autoload_lib(ignore: %w[assets tasks])\n",
            "    config.autoload_lib(ignore: %w[assets tasks domain])\n",
        )
        .edit(
            "db/schema.rb",
            "    t.string \"title\"\n    t.text \"body\"\n",
            "    t.string \"title\"\n    t.text \"body\"\n    t.string \"producer\"\n",
        )
        .write(
            "lib/domain/producers.rb",
            "module Domain\n  module Producers\n    VALUES = %w[alpha beta]\n  end\nend\n",
        )
        .write(
            "lib/domain/producers_ext.rb",
            "class ProducersExt\n  def self.add_gamma\n    Domain::Producers::VALUES << \"gamma\"\n  end\nend\n",
        )
        .edit(
            "app/controllers/articles_controller.rb",
            "class ArticlesController < ApplicationController\n",
            "require \"domain/producers_ext\"\n\nclass ArticlesController < ApplicationController\n",
        )
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "require \"domain/producers\"\n\nclass Article < ApplicationRecord\n  validates :producer, inclusion: { in: Domain::Producers::VALUES }\n\n",
        )
        .run_ruby(
            r#"
before = Article.new(title: "Hello", body: "Long enough body text", producer: "gamma")
raise "expected gamma invalid before mutation" if before.valid?
ProducersExt.add_gamma
good = Article.new(title: "Hello", body: "Long enough body text", producer: "gamma")
raise "expected gamma valid via live list" unless good.valid?
bad = Article.new(title: "Hello", body: "Long enough body text", producer: "delta")
raise "expected delta invalid" if bad.valid?
"#,
        );
    let emitted = std::fs::read_to_string(run.emitted.join("app/models/article.rb")).expect("article.rb");
    assert!(
        !emitted.contains("[\"alpha\", \"beta\"]"),
        "emitted article must not fold stale array:\n{emitted}"
    );
    run.assert_passes();
}
