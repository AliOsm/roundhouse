#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use emit_and_run::real_blog;

#[test]
fn a_model_keeps_its_own_body_beside_a_file_that_opens_it_for_a_nested_class() {
    for path in ["app/models/article/digest.rb", "lib/article/digest.rb"] {
        let run = real_blog()
            .edit(
                "app/models/article.rb",
                "validates :title, presence: true",
                "attr_accessor :fresh

  def freshen(value)
    self.fresh = value
    self
  end

  validates :title, presence: true",
            )
            .write(
                path,
                "class Article < ApplicationRecord
  class Digest
    def initialize(article)
      @article = article
    end

    def line = \"#{@article.title}: #{@article.comments.size}\"
  end
end
",
            )
            .write(
                "test/models/digest_test.rb",
                "require \"test_helper\"
class DigestTest < ActiveSupport::TestCase
  test \"the model and the nested class both work\" do
    article = Article.create!(title: \"Hello\", body: \"long enough body\")
    article.comments.create!(commenter: \"a\", body: \"b\")
    assert_equal \"Hello: 1\", Article::Digest.new(Article.find(article.id)).line
    assert_equal 3, article.freshen(3).fresh
    assert_not Article.new(body: \"long enough body\").valid?
  end
end
",
            )
            .run_test("test/models/digest_test.rb");
        run.assert_passes();
    }
}
