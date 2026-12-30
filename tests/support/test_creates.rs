//! A test's own `create` of an Array of rows, or with a block, as Rails runs them.

use super::emit_and_run;

pub const TEST: &str = "test/models/test_creates_test.rb";

pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("app/models/comment.rb", "class Comment < ApplicationRecord\n", "class Comment < ApplicationRecord\n  def self.create!(attributes = {})\n    attributes[:body] == \"b\" ? \"own\" : super\n  end\n\n")
        .write(
        TEST,
        r##"require "test_helper"
class TestCreatesTest < ActiveSupport::TestCase
  B = "A sufficiently long article body."
  test "statement" do
    assert_difference("Article.count", 2) { Article.create!([{ title: "a", body: B }, { title: "b", body: B }]) }
  end
  test "value" do
    made = Article.create!([{ title: "a", body: B }, { title: "b", body: B }])
    assert_equal %w[a b], made.map(&:title)
  end
  test "taken apart" do
    one, two = Article.create!([{ title: "a", body: B }, { title: "b", body: B }])
    assert_equal "ab", one.title + two.title
  end
  test "held" do
    rows = [{ title: "a", body: B }, { title: "b", body: B }]
    assert_equal 2, Article.create(rows).length
    assert_equal 2, Article.new(rows.first).title.length + 1
  end
  test "block" do
    made = Article.create!([{ title: "a" }, { title: "b" }]) { |a| a.body = B }
    assert_equal [B, B], made.map(&:body)
  end
  test "a create of the model's own" do
    assert_equal "own", Comment.create!(body: "b") { |c| raise "the block is the method's to run" }
  end
  test "one with a block" do
    assert_equal "t", Article.create!(body: B) { |a| a.title = "t" }.title
    made = Article.create(body: B) do |a|
      a.title = "u"
    end
    assert made.persisted?
    assert_equal "v", Article.new(body: B) { |a| a.title = "v" }.title
    assert_equal "w", articles(:one).comments.create(body: "c") { |c| c.commenter = "w" }.commenter
    assert_equal "x", articles(:one).comments.build(body: "b") { |c| c.commenter = "x" }.commenter
  end
end
"##,
    )
}
