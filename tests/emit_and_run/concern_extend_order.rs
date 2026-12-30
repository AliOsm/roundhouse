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

module Quiet
  def hush = "quiet"
end
"##;

/// Each `(class, body, what its `shout` answers)`, all in one app.
#[test]
fn an_extended_module_and_a_concerns_class_methods_answer_in_rubys_order() {
    let mut app = real_blog();
    for name in ["Loud", "Louder", "Outer", "Conc", "Hooked", "Quiet"] {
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
