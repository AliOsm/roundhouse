//! ActiveSupport's and Active Record's calls written in a test, which an app's own code has lowered. Rails 8.1's answers.

use super::emit_and_run;

pub const TEST: &str = "test/models/test_bodies_test.rb";

pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        // No push in the app's own code: a test's is saved all the same.
        .write("app/models/note.rb", "class Note < ApplicationRecord\n  self.table_name = \"comments\"\n  belongs_to :article\nend\n")
        .edit("app/models/article.rb", "  has_many :comments, dependent: :destroy\n", "  has_many :comments, dependent: :destroy\n  has_many :notes\n")
        .write(
            TEST,
            r##"require "test_helper"

class TestBodiesTest < ActiveSupport::TestCase
  BODY = "A sufficiently long article body."

  test "hashes and values" do
    assert_equal({ a: 1 }, { "a" => 1 }.symbolize_keys)
    assert_equal({ a: { b: 1 } }, { "a" => { "b" => 1 } }.deep_symbolize_keys)
    assert_equal({ "a" => 1 }, { a: 1 }.stringify_keys)
    assert_equal({ "a" => "b", "t" => nil }, { a: :b, t: nil }.as_json)
    assert_equal "1,234,567", 1234567.to_fs(:delimited)
    assert_equal "$1,234.50", 1234.5.to_fs(:currency)
    assert_equal "Foo Bar", "foo bar".titleize
    assert_equal 2, [1, 2, 3].second
    assert_equal [1, 2, 3], [1].including(2, 3)
    assert [1].exclude?(2)
    assert 1.in?([1, 2])
  end

  test "errors" do
    article = articles(:one)
    article.errors.add(:title, "is odd")
    assert_equal ["is odd"], article.errors[:title]
    article.errors.clear
    article.errors.add(:body, :too_short, count: 5)
    assert_equal ["Body is too short (minimum is 5 characters)"], article.errors.full_messages
  end

  test "the first or a new one" do
    made = Article.where(title: "first").first_or_create(body: BODY)
    assert made.persisted?
    assert_equal made.id, Article.where(title: "first").first_or_create!(body: "unread").id
    assert_equal "in the block", Article.where(title: "second").first_or_initialize { |a| a.title = "in the block" }.title
    assert_equal BODY, Article.where(title: "third").first_or_create { |a| a.body = BODY }.body
  end

  test "a push is saved" do
    article = articles(:one)
    before = Note.where(article_id: article.id).count
    article.notes << Note.new(commenter: "a", body: "b")
    article.notes.push(Note.new(commenter: "c", body: "d"))
    assert_equal before + 2, Note.where(article_id: article.id).count
  end
end
"##,
        )
}
