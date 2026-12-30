//! The ways a broadcast says what it renders and where it goes, from the class side too. The answers are turbo-rails 2.0.23's.

use super::emit_and_run;

pub const TEST: &str = "test/channels/forms_test.rb";

pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "app/services/forms.rb",
            r##"class Forms
  def self.of_a_record(article)
    article.broadcast_append_to "s", render: false
    article.broadcast_replace_to "s", attributes: { "data-foo" => "bar" }, html: "a"
    article.broadcast_update_to [article, :part], html: "b"
    article.broadcast_update_to "s", target: "t", template: "pages/plain"
    article.broadcast_remove_to nil
    article.broadcast_remove_to ["", nil]
    article.broadcast_prepend_to nil, "s", partial: "pages/both", locals: { mark: "c" }
    article.broadcast_render_to "s", partial: "pages/both", locals: { mark: "d" }
  end

  def self.of_the_channel(article)
    Turbo::StreamsChannel.broadcast_replace_to "c", target: "t", partial: "pages/both", locals: { article: article, mark: "e" }
    Turbo::StreamsChannel.broadcast_append_to article, :part, targets: ".t", partial: "pages/both", locals: { article: article, mark: "f" }
    Turbo::StreamsChannel.broadcast_render_to "c", partial: "pages/both", locals: { article: article, mark: "g" }
    Turbo::StreamsChannel.broadcast_update_later_to "c", target: "t", partial: "pages/both", locals: { article: article, mark: "h" }
    Turbo::StreamsChannel.broadcast_append_later_to "c", target: "t", html: "i"
    Turbo::StreamsChannel.broadcast_stream_to "c", content: "<i>j</i>"
  end

  # A String where the partial of the model's directory takes its record.
  def self.of_no_record(article)
    Turbo::StreamsChannel.broadcast_replace_to "n", target: "t", partial: "articles/titled", locals: { article: "text <" }
    article.broadcast_replace_to "n", partial: "articles/titled"
    Turbo::StreamsChannel.broadcast_replace_to "n", target: "t", partial: "articles/said", locals: { article: "text", mark: "!" }
  end

  def self.of_a_target_given(id)
    Turbo::StreamsChannel.broadcast_action_to "e", action: :replace, target: "#{id}", html: "ok"
    Turbo::StreamsChannel.broadcast_update_to "e", target: "t", html: "k", attributes: { "hidden" => false, "async" => true }
  end

  def self.of_a_record_named(article)
    Turbo::StreamsChannel.broadcast_remove_to "r", target: article
    Turbo::StreamsChannel.broadcast_append_to "r", target: [article, :part], content: ""
  end

  def self.of_two_formats
    Turbo::StreamsChannel.broadcast_update_to "f", target: "t", partial: "pages/two", locals: { zzz: "z" }
    Turbo::StreamsChannel.broadcast_render_to "f", partial: "pages/two", locals: { aaa: "a" }
  end

  def self.page
    ApplicationController.render("pages/plain", layout: false)
  end
end
"##,
        )
        .write("app/views/articles/_said.html.erb", "<%# locals: (article:, mark: nil) %>\n<u><%= article %><%= mark %></u>\n")
        .write("app/views/articles/_titled.html.erb", "<b><%= article.respond_to?(:title) ? article.title : article %></b>\n")
        .write("app/views/pages/plain.html.erb", "<p>plain</p>\n")
        .write("app/views/pages/_two.html.erb", "<b><%= zzz %></b>\n")
        .write("app/views/pages/_two.turbo_stream.erb", "<i><%= aaa %></i>\n")
        .write("app/views/pages/_both.html.erb", "<b><%= article.title %><%= mark %></b>\n")
        .write("app/views/pages/_both.turbo_stream.erb", "<%= turbo_stream.remove article %><i><%= mark %></i>\n")
        .write(
            "test/channels/forms_test.rb",
            r##"require "test_helper"

class FormsTest < ActionCable::Channel::TestCase
  include ActiveJob::TestHelper

  test "a record's" do
    article = articles(:one)
    Forms.of_a_record(article)
    id = "article_#{article.id}"
    assert_equal [
      %(<turbo-stream action="append" target="articles"><template></template></turbo-stream>),
      %(<turbo-stream data-foo="bar" action="replace" target="#{id}"><template>a</template></turbo-stream>),
      %(<turbo-stream action="update" target="t"><template><p>plain</p>\n</template></turbo-stream>),
      %(<turbo-stream action="prepend" target="articles"><template><b>#{article.title}c</b>\n</template></turbo-stream>),
      %(<turbo-stream action="remove" target="#{id}"></turbo-stream><i>d</i>\n)
    ], sent("s")
    assert_equal [%(<turbo-stream action="update" target="#{id}"><template>b</template></turbo-stream>)], sent("#{article.to_gid_param}:part")
  end

  test "the channel's" do
    article = articles(:one)
    perform_enqueued_jobs { Forms.of_the_channel(article) }
    id = "article_#{article.id}"
    assert_equal [
      %(<turbo-stream action="replace" target="t"><template><b>#{article.title}e</b>\n</template></turbo-stream>),
      %(<turbo-stream action="remove" target="#{id}"></turbo-stream><i>g</i>\n),
      %(<turbo-stream action="update" target="t"><template><b>#{article.title}h</b>\n</template></turbo-stream>),
      %(<turbo-stream action="append" target="t"><template>i</template></turbo-stream>),
      "<i>j</i>"
    ], sent("c")
    assert_equal [%(<turbo-stream action="append" targets=".t"><template><b>#{article.title}f</b>\n</template></turbo-stream>)],
      sent("#{article.to_gid_param}:part")
  end

  test "something that is no record" do
    article = articles(:one)
    Forms.of_no_record(article)
    assert_equal [
      %(<turbo-stream action="replace" target="t"><template><b>text &lt;</b>\n</template></turbo-stream>),
      %(<turbo-stream action="replace" target="article_#{article.id}"><template><b>#{article.title}</b>\n</template></turbo-stream>),
      %(<turbo-stream action="replace" target="t"><template><u>text!</u>\n</template></turbo-stream>)
    ], sent("n")
  end

  include Turbo::Broadcastable::TestHelper

  test "what a captured stream holds" do
    streams = capture_turbo_stream_broadcasts("h") do
      Turbo::StreamsChannel.broadcast_append_to "h", target: "t", html: %(<div id="m" class="c"><p id="in">x</p></div><br><i>y</i>)
      Turbo::StreamsChannel.broadcast_remove_to "h", target: "t"
    end
    children = streams.first.at("template").element_children
    assert_equal 3, children.length
    assert_equal "m", children.first["id"]
    assert_nil streams.last.at("template")
  end

  test "a target and attributes as a tag writes them" do
    Forms.of_a_target_given("slot\" data-injected=\"yes")
    assert_equal [
      %(<turbo-stream action="replace" target="slot&quot; data-injected=&quot;yes"><template>ok</template></turbo-stream>),
      %(<turbo-stream async="async" action="update" target="t"><template>k</template></turbo-stream>)
    ], sent("e")
  end

  test "a record for a target" do
    article = articles(:one)
    Forms.of_a_record_named(article)
    Turbo::StreamsChannel.broadcast_remove_to "r", target: article
    removed = %(<turbo-stream action="remove" target="article_#{article.id}"></turbo-stream>)
    assert_equal [removed, %(<turbo-stream action="append" target="part_article_#{article.id}"><template></template></turbo-stream>), removed], sent("r")
  end

  test "two formats of a partial that read different locals" do
    Forms.of_two_formats
    assert_equal [%(<turbo-stream action="update" target="t"><template><b>z</b>\n</template></turbo-stream>), "<i>a</i>\n"], sent("f")
  end

  test "a page with no layout" do
    assert_equal "<p>plain</p>\n", Forms.page
  end

  test "options held in a local" do
    article = articles(:one)
    options = { html: "k", attributes: { method: :morph } }
    Turbo::StreamsChannel.broadcast_update_to "o", target: "t", **options
    assert_equal [%(<turbo-stream method="morph" action="update" target="t"><template>k</template></turbo-stream>)], sent("o")
    assert_not_nil article
  end

  private

  def sent(stream)
    broadcasts(stream).map { |text| JSON.parse(text) }
  end
end
"##,
        )
}
