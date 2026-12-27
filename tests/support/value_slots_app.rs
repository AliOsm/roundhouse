//! #1719: what Ruby lets share one place and Rust gives one type: an argument left to its default, `nil` or a nested
//! Hash beside a value, `flag && "x"`, a `case` with no `else`, a method that answers a String or nil.
//!
//! The answers are Rails 8.1.4's for the same model test.

use super::emit_and_run;

const METHODS: &str = r##"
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
  def self.found: (bool flag) -> String?
  def self.counted: (bool flag) -> Integer?
  def self.option_report: () -> String
end
";

const TEST: &str = r##"require "test_helper"

class ArticleTest < ActiveSupport::TestCase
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
