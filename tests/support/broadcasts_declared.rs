//! `broadcasts` and `broadcasts_to` with a `partial:` and `locals:`, and a nullable column's `parameterize`. The answers are
//! turbo-rails 2.0.23's.

use super::emit_and_run;

pub const TEST: &str = "test/channels/declared_test.rb";

pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  broadcasts \"front\", inserts_by: :prepend, target: \"list\", partial: \"articles/row\", locals: { mark: \"!\" }\n\n  def slug\n    title.parameterize\n  end\n")
        .edit(
            "app/models/comment.rb",
            "class Comment < ApplicationRecord\n",
            "class Comment < ApplicationRecord\n  broadcasts_to ->(comment) { [comment.article, :notes] }, target: ->(comment) { \"notes_#{comment.article_id}\" }, partial: \"articles/note\", locals: { mark: \"?\" }\n\n",
        )
        .write(
            "app/models/note.rb",
            "class Note < ApplicationRecord\n  self.table_name = \"comments\"\n  belongs_to :article, optional: true\n\n  broadcasts_to :article, inserts_by: :before, target: \"end\", partial: \"articles/mark\", locals: { mark: \"1\" }\n  broadcasts_to :commenter, partial: \"articles/mark\", locals: { mark: \"2\" }\nend\n",
        )
        .write("app/views/articles/_mark.html.erb", "<u><%= mark %></u>\n")
        .write("app/views/articles/_row.html.erb", "<b><%= article.title.parameterize(separator: \"_\") %><%= mark %></b>\n")
        .write("app/views/articles/_note.html.erb", "<i><%= comment.body %><%= mark %></i>\n")
        .write(
            TEST,
            r##"require "test_helper"

class DeclaredTest < ActionCable::Channel::TestCase
  include ActiveJob::TestHelper

  test "broadcasts" do
    article = nil
    perform_enqueued_jobs { article = Article.create!(title: "Hello World", body: "A sufficiently long article body.") }
    assert_equal [%(<turbo-stream action="prepend" target="list"><template><b>hello_world!</b>\n</template></turbo-stream>)], sent("front")
    perform_enqueued_jobs { article.update!(title: "Good Bye") }
    assert_equal "good-bye", article.slug
    replaced = %(<turbo-stream action="replace" target="article_#{article.id}"><template><b>good_bye!</b>\n</template></turbo-stream>)
    assert_equal [replaced], sent(article.to_gid_param)
    article.destroy!
    assert_equal [replaced, %(<turbo-stream action="remove" target="article_#{article.id}"></turbo-stream>)], sent(article.to_gid_param)
  end

  test "broadcasts_to" do
    article = articles(:one)
    comment = nil
    perform_enqueued_jobs { comment = article.comments.create!(commenter: "c", body: "first") }
    assert_equal [%(<turbo-stream action="append" target="notes_#{article.id}"><template><i>first?</i>\n</template></turbo-stream>)],
      sent("#{article.to_gid_param}:notes")
    comment.destroy!
    assert_equal %(<turbo-stream action="remove" target="comment_#{comment.id}"></turbo-stream>), sent("#{article.to_gid_param}:notes").last
  end

  test "to one stream, which may be blank" do
    article = articles(:one)
    note = nil
    perform_enqueued_jobs { note = Note.create!(article: article, commenter: "carol", body: "b") }
    assert_equal [%(<turbo-stream action="before" target="end"><template><u>1</u>\n</template></turbo-stream>)], sent(article.to_gid_param)
    assert_equal [%(<turbo-stream action="append" target="notes"><template><u>2</u>\n</template></turbo-stream>)], sent("carol")
    note.destroy!
    assert_equal %(<turbo-stream action="remove" target="note_#{note.id}"></turbo-stream>), sent("carol").last
  end

  test "a title that is nil has no slug" do
    assert_raises(NoMethodError) { Article.new.slug }
  end

  def sent(stream)
    broadcasts(stream).map { |text| JSON.parse(text) }
  end
end
"##,
        )
}
