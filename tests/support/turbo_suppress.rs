//! `suppressing_turbo_broadcasts` keeps the records of the class it is called on quiet, and nothing else. The answers are
//! turbo-rails 2.0.23's.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/quiets_controller_test.rb";

pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  resources :quiets, only: :show\n")
        .write(
            "app/models/memo.rb",
            "class Memo < ApplicationRecord\n  self.table_name = \"articles\"\n\n  broadcasts_to ->(memo) { \"memos\" }\n\n  def tell\n    broadcast_remove_to \"s\"\n  end\nend\n",
        )
        .write("app/views/memos/_memo.html.erb", "<p><%= memo.title %></p>\n")
        .write(
            "app/services/quiet.rb",
            r##"class Quiet
  def self.run(memo, article)
    Memo.suppressing_turbo_broadcasts do
      memo.broadcast_remove_to "s"
      memo.tell
      article.broadcast_remove_to "s"
      Turbo::StreamsChannel.broadcast_remove_to "s", target: "x"
    end
    memo.tell
  end

  def self.save(title)
    Memo.suppressing_turbo_broadcasts { Memo.create!(title: title, body: "long enough body text") }
  end

  def self.each(classes, memo)
    classes.each do |held|
      held.suppressing_turbo_broadcasts { memo.broadcast_remove_to "h" }
    end
  end

  def self.asked
    inside = Memo.suppressing_turbo_broadcasts { [Memo.suppressed_turbo_broadcasts?, Article.suppressed_turbo_broadcasts?] }
    (inside + [Memo.suppressed_turbo_broadcasts?]).map { |asked| asked ? "quiet" : "heard" }
  end
end
"##,
        )
        .write(
            "app/controllers/quiets_controller.rb",
            r##"class QuietsController < ApplicationController
  def show
    @memo = Memo.find(params[:id])
    Memo.suppressing_turbo_broadcasts { @memo.broadcast_replace_to "c", html: "a" }
    @memo.broadcast_replace_to "c", html: "b"
    head :ok
  end
end
"##,
        )
        .write(
            "test/controllers/quiets_controller_test.rb",
            r##"require "test_helper"

class QuietsControllerTest < ActionDispatch::IntegrationTest
  include ActionCable::TestHelper
  include ActiveJob::TestHelper

  test "the class's own records and no other's" do
    memo = Quiet.save("m")
    article = Article.first
    Quiet.run(memo, article)
    assert_equal [
      %(<turbo-stream action="remove" target="article_#{article.id}"></turbo-stream>),
      %(<turbo-stream action="remove" target="x"></turbo-stream>),
      %(<turbo-stream action="remove" target="memo_#{memo.id}"></turbo-stream>)
    ], broadcasts("s").map { |sent| JSON.parse(sent) }
    assert_equal %w[quiet heard heard], Quiet.asked
  end

  test "a class held in a variable" do
    memo = Quiet.save("m")
    Quiet.each([Memo, Article], memo)
    assert_equal 1, broadcasts("h").length
  end

  test "what a declaration sends" do
    memo = perform_enqueued_jobs { Quiet.save("m") }
    assert_equal [], broadcasts("memos")
    perform_enqueued_jobs { Memo.create!(title: "loud", body: "long enough body text") }
    assert_equal 1, broadcasts("memos").length
    memo.destroy
    assert_equal %(<turbo-stream action="remove" target="memo_#{memo.id}"></turbo-stream>), JSON.parse(broadcasts("memos").last)
  end

  test "a controller's" do
    memo = Quiet.save("m")
    get quiet_url(memo)
    assert_equal [%(<turbo-stream action="replace" target="memo_#{memo.id}"><template>b</template></turbo-stream>)],
      broadcasts("c").map { |sent| JSON.parse(sent) }
  end
end
"##,
        )
}
