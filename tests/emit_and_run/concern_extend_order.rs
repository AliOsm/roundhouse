//! `class_methods` reach an includer through `extend` in Rails, so a module
//! it extends after the `include` answers first, and `super` reaches the
//! Concern's. Expected values are ActiveSupport's.

use super::emit_and_run;
use emit_and_run::real_blog;

const MODULES: &str = r##"module Loud
  def shout = "loud"
end

module Louder
  def shout = "loud, " + super
end

module Outer
  extend ActiveSupport::Concern

  class_methods do
    def shout = "outer, " + super
  end
end

module Conc
  extend ActiveSupport::Concern

  class_methods do
    def shout = "concern"
    def whisper = "whisper"
  end
end

module Hooked
  extend ActiveSupport::Concern
  include Conc

  included do
    extend Louder
  end
end

module Deep
  extend ActiveSupport::Concern

  included do
    extend Loud
  end
end

module Over
  extend ActiveSupport::Concern
  include Deep

  class_methods do
    def shout = "over"
    def whisper = "whisper"
  end
end

module Quiet
  def hush = "quiet"
end
"##;

/// Each `(class, body, what its `shout` answers)`, all in one app.
#[test]
fn an_extended_module_and_a_concerns_class_methods_answer_in_rubys_order() {
    let mut app = real_blog();
    for name in ["Loud", "Louder", "Outer", "Conc", "Hooked", "Deep", "Over", "Quiet"] {
        app = app.write(&format!("app/models/concerns/{}.rb", name.to_lowercase()), &module_of(name));
    }
    let cases = [
        ("Below", "  include Conc\n  extend Loud\n", "loud"),
        ("Above", "  extend Loud\n  include Conc\n", "concern"),
        ("Chained", "  include Conc\n  extend Louder\n", "loud, concern"),
        ("Inblock", "  include Hooked\n", "loud, concern"),
        ("Twice", "  include Conc\n  include Outer\n  extend Louder\n", "loud, outer, concern"),
        ("Own", "  include Conc\n  extend Louder\n  def self.shout = \"own, \" + super\n", "own, loud, concern"),
        ("Selfdot", "  include Conc\n  self.extend Loud\n", "loud"),
        ("Dependency", "  include Over\n", "over"),
        ("Dependencyunder", "  include Over\n  extend Loud\n", "loud"),
        ("Shadowed", "  class Conc\n    X = 1\n  end\n  include ::Conc\n  extend Loud\n", "loud"),
        ("Unrelated", "  include Conc\n  extend Quiet\n", "concern"),
    ];
    let mut script = String::from("wrong = []\n");
    for (name, body, shout) in cases {
        app = app.write(&format!("app/models/{}.rb", name.to_lowercase()), &format!("class {name}\n{body}end\n"));
        script.push_str(&format!("wrong << [\"{name}\", {name}.shout, {name}.whisper] unless {name}.shout == \"{shout}\" && {name}.whisper == \"whisper\"\n"));
    }
    script.push_str("wrong << [\"Article\", Article.shout] unless Article.shout == \"loud, concern\"\nraise wrong.inspect unless wrong.empty?\n");
    app.edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  include Conc\n  extend Louder\n")
        .run_ruby(&script)
        .assert_passes();
}

fn module_of(name: &str) -> String {
    let start = MODULES.find(&format!("module {name}\n")).expect("a module of that name");
    let end = MODULES[start..].find("\nend\n").expect("its end") + start + "\nend\n".len();
    MODULES[start..end].to_string()
}

const TAGS: &str = r#"module Tags
  extend ActiveSupport::Concern

  class_methods do
    def shout = "concern"
    def tagged(name) = has_many(name, class_name: "Comment", foreign_key: :article_id)
    def noted = (@noted ||= []) << @limit
    def notes = @noted
  end
end
"#;

/// A name the extended module lacks is still the class's own copy: a macro
/// declares its association, and a call in the body keeps its place.
#[test]
fn a_clash_leaves_the_other_class_methods_as_they_were() {
    real_blog()
        .write("app/models/concerns/tags.rb", TAGS)
        .write("app/models/concerns/loud.rb", "module Loud\n  def shout = \"loud\"\nend\n")
        .write("app/models/ordered.rb", "class Ordered\n  include Tags\n  @limit = 2\n  noted\n  @limit = 3\n  noted\n  extend Loud\nend\n")
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  include Tags\n  extend Loud\n  tagged :extra_comments\n")
        .run_ruby("got = [Ordered.shout, Ordered.notes, Article.shout, Article.new.respond_to?(:extra_comments)]\nraise got.inspect unless got == ['loud', [2, 3], 'loud', true]\n")
        .assert_passes();
}

/// What one includer has overridden is not in the ancestors of another, whose copy would reach it by `super`.
#[test]
fn includers_with_other_clashes_do_not_share_a_module() {
    real_blog()
        .write("app/models/concerns/pair.rb", "module Pair\n  extend ActiveSupport::Concern\n\n  class_methods do\n    def one = \"pair one\"\n    def two = \"pair, \" + super\n  end\nend\n")
        .write("app/models/concerns/has_one_name.rb", "module HasOneName\n  def one = \"first\"\nend\n")
        .write("app/models/concerns/has_two_name.rb", "module HasTwoName\n  def two = \"second, \" + super\nend\n")
        .write("app/models/pair_base.rb", "class PairBase\n  def self.two = \"base\"\nend\n")
        .write("app/models/pair_a.rb", "class PairA < PairBase\n  include Pair\n  extend HasOneName\nend\n")
        .write("app/models/pair_b.rb", "class PairB < PairBase\n  include Pair\n  extend HasTwoName\nend\n")
        .run_ruby("got = [PairA.one, PairA.two, PairB.one, PairB.two]\nraise got.inspect unless got == ['first', 'pair, base', 'pair one', 'second, pair, base']\n")
        .assert_passes();
}
