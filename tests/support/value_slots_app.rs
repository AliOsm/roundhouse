//! #1719: what Ruby lets share one place and Rust gives one type: an argument left to its default, `nil` or a nested
//! Hash beside a value, `flag && "x"`, a `case` with no `else`, a method that answers a String or nil.
//!
//! The answers are Rails 8.1.4's for the same model test.

use super::emit_and_run;

const METHODS: &str = r##"
  def self.shown(value)
    value.nil? ? "nil" : value.to_s
  end

  def self.shown_at(opts, key)
    shown(opts[key])
  end

  def self.names(list)
    list.map { |x| x.to_s }.join(",")
  end

  def self.names_or_none(list = nil)
    return "none" if list.nil?
    names(list)
  end

  def bump
    self.title = "#{title}!"
    true
  end

  def boxed_report
    self.title = "One"
    count = 2
    words = ["x", "y"]
    held = { n: count, ok: false, none: nil, list: words, inner: { a: nil, b: [1, "z"] } }
    reads = [Article.shown_at(held, :n), Article.shown_at(held, :ok), Article.shown_at(held, :none), Article.shown_at(held, :gone)]
    inline = [Article.shown_at({}, :a), Article.shown_at({ a: false, b: 1 }, :a), Article.shown_at({ a: title && "yes" }, :a), Article.shown_at({ a: (5 if title.nil?) }, :a)]
    flag = count > 1
    kept = flag && "kept"
    asked = [Article.shown(flag && "hot"), Article.shown(!flag && "cold"), Article.shown(("rtl" if !flag)), Article.shown(kept)]
    once = [Article.shown(bump && "hit"), Article.shown(!bump || "miss"), Article.shown_at({ a: (bump && 4), b: nil }, :a)]
    "#{reads.join(",")}|#{inline.join(",")}|#{asked.join(",")}|#{once.join(",")}|#{title}"
  end

  def self.list_report
    parts = [42, "a", nil, false]
    names = ["p", "q"]
    gaps = ["a", nil]
    "#{Article.names(parts)}|#{Article.names([1.5, :b, nil])}|#{gaps.map { |g| g.nil?.to_s }.join(",")}|#{Article.names_or_none(names)}|#{Article.names_or_none([1, "b"])}|#{Article.names_or_none}|#{names.join}"
  end

  def self.found(flag)
    return nil unless flag
    "found"
  end

  def self.counted(flag)
    flag ? 3 : nil
  end

  def self.option_report
    a = Article.found(true)
    b = Article.found(false)
    text = "found"
    strings = [a == text, text == b, a == b, "found" == Article.found(true), "found" != Article.found(false)]
    numbers = [Article.counted(true) == 3, Article.counted(false) == 3, 3 != Article.counted(false), Article.counted(false).nil?]
    "#{strings.map { |x| x.to_s }.join(",")}|#{numbers.map { |x| x.to_s }.join(",")}|#{Article.found(true)}|#{Article.found(false)}|"
  end
"##;

const SIGNATURES: &str = "class Article < ApplicationRecord
  def self.shown: (untyped value) -> String
  def self.shown_at: (Hash[Symbol, untyped] opts, Symbol key) -> String
  def self.names: (Array[untyped] list) -> String
  def self.names_or_none: (?Array[untyped]? list) -> String
  def bump: () -> bool
  def boxed_report: () -> String
  def self.list_report: () -> String
  def self.found: (bool flag) -> String?
  def self.counted: (bool flag) -> Integer?
  def self.option_report: () -> String
end
";

const TEST: &str = r##"require "test_helper"

class ArticleTest < ActiveSupport::TestCase
  test "value slots boxed parts" do
    article = articles(:one)
    assert_equal "2,false,nil,nil|nil,false,yes,nil|hot,false,nil,kept|hit,miss,4|One!!!", article.boxed_report
  end

  test "value slots lists" do
    assert_equal "42,a,,false|1.5,b,|false,true|p,q|1,b|none|pq", Article.list_report
  end

  test "value slots options" do
    assert_equal "true,false,false,true,true|true,false,true,true|found||", Article.option_report
  end
end
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("app/models/article.rb", "  validates :title, presence: true\n", &format!("  validates :title, presence: true\n{METHODS}"))
        .write("sig/article.rbs", SIGNATURES)
        .write("test/models/article_test.rb", TEST)
}
