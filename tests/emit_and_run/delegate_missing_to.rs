//! `delegate_missing_to` in a class of the app. The expected answers are
//! Active Support 8.1.4's for the same classes.

use super::emit_and_run;

const PLAIN: &str = r##"class ApplicationDecorator
  delegate_missing_to :@object
  delegate :title, to: :@object, prefix: :own

  def initialize(object)
    @object = object
  end

  def self.wrap(object) = new(object)
end
"##;

const ARTICLE: &str = r##"class ArticleDecorator < ApplicationDecorator
  def shout = title.upcase

  def body = "own " + super
end
"##;

const SERIES: &str = r##"class Series
  include Enumerable
  delegate_missing_to :values

  attr_reader :values

  def initialize(values)
    @values = values
  end

  def each(&block)
    values.each(&block)
  end
end
"##;

const MAYBE: &str = r##"class MaybeHeld
  delegate_missing_to :held, allow_nil: true

  def initialize(held)
    @held = held
  end

  private

  attr_reader :held
end
"##;

const TOOL: &str = r##"class Tool
  def run(size, unit: "cm", &block) = "#{size}#{unit}#{block ? block.call : nil}"
  def bare(*args, **opts) = [args, opts]

  private

  def hidden = 1
end
"##;

const SCRIPT: &str = r##"
want = ->(got, right) { raise "got #{got.inspect}, not #{right.inspect}" unless got == right }
raised = ->(kind, &call) do
  call.call
  raise "nothing raised"
rescue kind => e
  e.message
end

article = ArticleDecorator.wrap(Article.new(title: "t", body: "a body"))
want.(article.title, "t")
want.(article.shout, "T")
want.(article.own_title, "t")
want.(article.body, "own a body")
want.([article.respond_to?(:title), article.respond_to?(:nope)], [true, false])
want.(raised.(NoMethodError) { article.nope }.include?("nope"), true)
article.title = "u"
want.(article.title, "u")

series = Series.new([3, 1, 2])
want.([series.last, series[1], series.size, series.sort, series.map { |v| v * 2 }], [2, 1, 3, [1, 2, 3], [6, 2, 4]])

tool = ApplicationDecorator.new(Tool.new)
want.([tool.run(1), tool.run(2, unit: "m") { "!" }], ["1cm", "2m!"])
want.([tool.bare, tool.bare(1, a: 2), tool.bare({ b: 1 })], [[[], {}], [[1], { a: 2 }], [[{ b: 1 }], {}]])
raised.(NoMethodError) { tool.hidden }
want.([tool.respond_to?(:hidden), tool.respond_to?(:hidden, true)], [false, false])

want.(MaybeHeld.new(nil).title, nil)
want.(MaybeHeld.new(Tool.new).run(4), "4cm")
want.(raised.(NoMethodError) { ApplicationDecorator.new(nil).title }, "title delegated to @object, but @object is nil")
want.(raised.(NoMethodError) { Series.new(nil).last }, "last delegated to values, but values is nil")
puts "ok"
"##;

#[test]
fn a_class_answers_what_it_delegates_the_missing_to() {
    let run = emit_and_run::real_blog()
        .write("app/decorators/application_decorator.rb", PLAIN)
        .write("app/decorators/article_decorator.rb", ARTICLE)
        .write("app/models/series.rb", SERIES)
        .write("app/models/maybe_held.rb", MAYBE)
        .write("app/models/tool.rb", TOOL)
        .run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("ok"), "{}", run.stdout);
}

const NATIVE: &str = r##"class Desk
  def self.title = ArticleDecorator.wrap(Article.new(title: "t", body: "a body")).title
  def self.shout = ArticleDecorator.wrap(Article.new(title: "t", body: "a body")).shout
  def self.tool = ApplicationDecorator.new(Tool.new).run(1)
  def self.unit = ApplicationDecorator.new(Tool.new).run(2, unit: "m")
  def self.series = "#{Series.new([3, 1, 2]).last} #{Series.new([3, 1, 2]).size}"
end
"##;

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_class_answers_what_it_delegates_the_missing_to_natively() {
    let run = emit_and_run::real_blog()
        .write("app/decorators/application_decorator.rb", PLAIN)
        .write("app/decorators/article_decorator.rb", ARTICLE)
        .write("app/models/series.rb", SERIES)
        .write("app/models/tool.rb", TOOL)
        .write("app/models/desk.rb", NATIVE)
        .run_spinel("puts [Desk.title, Desk.shout, Desk.tool, Desk.unit, Desk.series].join(\"|\")\n");
    run.assert_passes();
    assert!(run.stdout.contains("t|T|1cm|2m|2 3"), "{}", run.stdout);
}
