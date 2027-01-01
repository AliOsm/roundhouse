//! Shared app exercising forwarded anonymous positional rest (`*`) in models,
//! controllers, keyword defaults, and `before_action` filters (run on CRuby in
//! `argument_forwarding` and natively on Spinel in
//! `spinel_toolchain::forwarded_anonymous_rest`).

use super::emit_and_run;

const ARTICLE_EXTRA: &str = r#"  def notify_rest(kind, *)
    format_rest(kind, *)
  end

  def self.count_rest(*)
    new.count_args(*)
  end

  def rest_default(*, k: [*])
    k
  end

  def format_rest(kind, *parts)
    [kind, *parts].join(":")
  end

  def count_args(*items)
    items.length
  end
"#;

const CONTROLLER: &str = r#"class RestForwardsController < ApplicationController
  before_action :record_rest

  def show
    render plain: [
      @prepared,
      forward_tag("t", "a", "b"),
      with_kw_default("x", "y").join("+")
    ].join("|")
  end

  private

  def record_rest(*)
    @prepared = note(*)
  end

  def note(*items)
    "prep:#{items.length}"
  end

  def forward_tag(tag, *)
    join_parts(tag, *)
  end

  def with_kw_default(*, k: [*])
    k
  end

  def join_parts(*parts)
    parts.join("-")
  end
end
"#;

pub const SCRIPT: &str = r##"
def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end

article = Article.new
check("model instance forward", article.notify_rest("info", "a", "b"), "info:a:b")
check("model class forward", Article.count_rest(1, 2, 3), 3)
check("model kw default", article.rest_default("p", "q"), ["p", "q"])

c = RestForwardsController.new
c.params = {}
c.process_action(:show)
check("controller forward + before_action", c.response_body, "prep:0|t-a-b|x+y")
puts "forwarded anonymous rest passed"
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            &format!("class Article < ApplicationRecord\n{ARTICLE_EXTRA}"),
        )
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  get \"/rest_forwards\", to: \"rest_forwards#show\"\n",
        )
        .write("app/controllers/rest_forwards_controller.rb", CONTROLLER)
}
