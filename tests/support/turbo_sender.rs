//! A service that broadcasts for a record it is given, with turbo-rails 2.0.23's answers under Rails 8.1.4.

use super::emit_and_run;

/// A service and a controller's record ask for the broadcast, by type rather than by a model's own body.
pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "app/services/sender.rb",
            r##"class Sender
  def self.later(article)
    article.broadcast_update_later_to "s", target: "x", partial: "notes/line", locals: { mark: "*" }
  end

  def self.run(article)
    article.broadcast_remove_to "s"
    article.broadcast_update_to "s", target: "x", html: "text"
    article.broadcast_append_to "s", html: "a"
    article.broadcast_prepend_to "s", targets: ".n", html: "b"
    article.broadcast_replace_to article, :list, html: "c"
    article.broadcast_action_to "s", action: "flash", html: "d", attributes: { "data-a": 1 }
    article.broadcast_before_to "s", target: [article, :row], html: "e"
    article.broadcast_append html: "f"
    article.broadcast_remove
    article.broadcast_replace_to "s", partial: "notes/line", locals: { mark: "!" }
    article.broadcast_render_to "s", partial: "notes/frag", locals: { mark: "?" }
  end
end
"##,
        )
        .write("app/views/notes/_line.html.erb", "<i><%= article.title %><%= mark %></i>\n")
        .write("app/views/notes/_frag.turbo_stream.erb", "<%= turbo_stream.remove article %><b><%= mark %></b>\n")
        .write(
            "test/channels/sender_test.rb",
            r##"require "test_helper"

class SenderTest < ActionCable::Channel::TestCase
  include ActiveJob::TestHelper

  test "a broadcast for later is a job's" do
    article = articles(:one)
    Sender.later(article)
    assert_equal [], broadcasts("s")
    perform_enqueued_jobs { Sender.later(article) }
    assert_includes broadcasts("s").map { |sent| JSON.parse(sent) }, %(<turbo-stream action="update" target="x"><template><i>#{article.title}*</i>\n</template></turbo-stream>)
  end

  test "what a service's broadcasts send" do
    article = articles(:one)
    id = article.id
    own = article.to_gid_param
    Sender.run(article)
    assert_equal [
      %(<turbo-stream action="remove" target="article_#{id}"></turbo-stream>),
      %(<turbo-stream action="update" target="x"><template>text</template></turbo-stream>),
      %(<turbo-stream action="append" target="articles"><template>a</template></turbo-stream>),
      %(<turbo-stream action="prepend" targets=".n"><template>b</template></turbo-stream>),
      %(<turbo-stream data-a="1" action="flash" target="articles"><template>d</template></turbo-stream>),
      %(<turbo-stream action="before" target="row_article_#{id}"><template>e</template></turbo-stream>),
      %(<turbo-stream action="replace" target="article_#{id}"><template><i>#{article.title}!</i>\n</template></turbo-stream>),
      %(<turbo-stream action="remove" target="article_#{id}"></turbo-stream><b>?</b>\n)
    ], broadcasts("s").map { |sent| JSON.parse(sent) }
    assert_equal [%(<turbo-stream action="replace" target="article_#{id}"><template>c</template></turbo-stream>)],
      broadcasts("#{own}:list").map { |sent| JSON.parse(sent) }
    assert_equal [
      %(<turbo-stream action="append" target="articles"><template>f</template></turbo-stream>),
      %(<turbo-stream action="remove" target="article_#{id}"></turbo-stream>)
    ], broadcasts(own).map { |sent| JSON.parse(sent) }
  end
end
"##,
        )
}

pub const TEST: &str = "test/channels/sender_test.rb";
