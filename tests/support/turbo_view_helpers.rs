//! turbo-rails' helpers in a view, each way they are written. The answers are turbo-rails 2.0.23's own.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/helpers_controller_test.rb";

/// The markup of each line, and what Rails writes for it. `ID` is the article's; a stream's signature is left out.
const FRAMES: &[(&str, &str)] = &[
    (r#"turbo_frame_tag("tray") { tag.p("tray!") }"#, r#"<turbo-frame id="tray"><p>tray!</p></turbo-frame>"#),
    (r#"turbo_frame_tag(record)"#, r#"<turbo-frame id="article_ID"></turbo-frame>"#),
    (r#"turbo_frame_tag(record, "comments")"#, r#"<turbo-frame id="comments_article_ID"></turbo-frame>"#),
    (r#"turbo_frame_tag(Article)"#, r#"<turbo-frame id="new_article"></turbo-frame>"#),
    (r#"turbo_frame_tag(Article, :edit)"#, r#"<turbo-frame id="edit_article"></turbo-frame>"#),
    (r#"turbo_frame_tag(["foo", 1, 2])"#, r#"<turbo-frame id="foo_1_2"></turbo-frame>"#),
    (r#"turbo_frame_tag("a", 1, "b")"#, r#"<turbo-frame id="a_1_b"></turbo-frame>"#),
    (r#"turbo_frame_tag("message", src: record)"#, r#"<turbo-frame id="message" src="/articles/ID"></turbo-frame>"#),
    (
        r#"turbo_frame_tag(record, "x", class: "k", src: nil, target: "_top") { "text <" }"#,
        r#"<turbo-frame class="k" id="x_article_ID" target="_top">text &lt;</turbo-frame>"#,
    ),
    (r#"turbo_frame_tag("s") { "t".html_safe }"#, r#"<turbo-frame id="s">t</turbo-frame>"#),
    (r#"turbo_frame_tag("n", src: Article.new)"#, r#"<turbo-frame id="n" src="/articles"></turbo-frame>"#),
    (r#"turbo_frame_tag("n", src: draft)"#, r#"<turbo-frame id="n" src="/articles"></turbo-frame>"#),
];

const SOURCES: &[(&str, &str)] = &[
    (
        r#"turbo_stream_from("m", "signed-stream-name": "stale")"#,
        r#"<turbo-cable-stream-source channel="Turbo::StreamsChannel" signed-stream-name="Im0i"></turbo-cable-stream-source>"#,
    ),
    (
        r#"turbo_stream_from("messages", data: { stream_target: "source" })"#,
        r#"<turbo-cable-stream-source data-stream-target="source" channel="Turbo::StreamsChannel" signed-stream-name="Im1lc3NhZ2VzIg=="></turbo-cable-stream-source>"#,
    ),
    (
        r#"turbo_stream_from("messages", channel: "Non", data: { payload: 1 })"#,
        r#"<turbo-cable-stream-source channel="Non" data-payload="1" signed-stream-name="Im1lc3NhZ2VzIg=="></turbo-cable-stream-source>"#,
    ),
    (
        r#"turbo_stream_from("m", id: "z", channel: "C", class: "q")"#,
        r#"<turbo-cable-stream-source id="z" channel="C" class="q" signed-stream-name="Im0i"></turbo-cable-stream-source>"#,
    ),
    (
        r#"turbo_stream_from("m", channel: named)"#,
        r#"<turbo-cable-stream-source channel="Given" signed-stream-name="Im0i"></turbo-cable-stream-source>"#,
    ),
    (
        r#"turbo_stream_from("channel", nil, "", "messages")"#,
        r#"<turbo-cable-stream-source channel="Turbo::StreamsChannel" signed-stream-name="ImNoYW5uZWw6OjptZXNzYWdlcyI="></turbo-cable-stream-source>"#,
    ),
];

const STREAMS: &[(&str, &str)] = &[
    (r#"turbo_stream.update("t") { tag.span "Hello" }"#, r#"<turbo-stream action="update" target="t"><template><span>Hello</span></template></turbo-stream>"#),
    (r#"turbo_stream.refresh"#, r#"<turbo-stream action="refresh"></turbo-stream>"#),
    (r#"turbo_stream.refresh(request_id: "def")"#, r#"<turbo-stream request-id="def" action="refresh"></turbo-stream>"#),
    (
        r#"turbo_stream.refresh(method: :morph, scroll: :preserve)"#,
        r#"<turbo-stream method="morph" scroll="preserve" action="refresh"></turbo-stream>"#,
    ),
    (r#"turbo_stream.update(titled)"#, "<turbo-stream action=\"update\" target=\"article_ID\"><template><h2>TITLE</h2>\n</template></turbo-stream>"),
    (r#"turbo_stream.append("t", titled)"#, "<turbo-stream action=\"append\" target=\"t\"><template><h2>TITLE</h2>\n</template></turbo-stream>"),
    (
        r#"turbo_stream.update("t", partial: "helpers/boxed") { "in <" }"#,
        "<turbo-stream action=\"update\" target=\"t\"><template><p>in &lt;</p>\n</template></turbo-stream>",
    ),
    (
        r#"turbo_stream.update("t", layout: "helpers/boxed") { tag.i "in" }"#,
        "<turbo-stream action=\"update\" target=\"t\"><template><p><i>in</i></p>\n</template></turbo-stream>",
    ),
    (r#"turbo_stream.action(:highlight, "x")"#, r#"<turbo-stream action="highlight" target="x"><template></template></turbo-stream>"#),
    (r#"turbo_stream.action_all(:highlight, ".x")"#, r#"<turbo-stream action="highlight" targets=".x"><template></template></turbo-stream>"#),
    (r#"turbo_stream.action(:highlight, "x", "c", method: :morph)"#, r#"<turbo-stream method="morph" action="highlight" target="x"><template>c</template></turbo-stream>"#),
    (r#"turbo_stream.append("t", "raw <b>")"#, r#"<turbo-stream action="append" target="t"><template>raw <b></template></turbo-stream>"#),
    (r#"turbo_stream.append("t", html: "<b>")"#, r#"<turbo-stream action="append" target="t"><template>&lt;b&gt;</template></turbo-stream>"#),
    (r#"turbo_stream.append("t", plain: "<b>")"#, r#"<turbo-stream action="append" target="t"><template><b></template></turbo-stream>"#),
    (r#"turbo_stream.update("t", nil)"#, r#"<turbo-stream action="update" target="t"><template></template></turbo-stream>"#),
    (r#"turbo_stream.update("t")"#, r#"<turbo-stream action="update" target="t"><template></template></turbo-stream>"#),
    (r#"turbo_stream.update([record, "z"], "c")"#, r#"<turbo-stream action="update" target="z_article_ID"><template>c</template></turbo-stream>"#),
    (r#"turbo_stream.remove(Article)"#, r#"<turbo-stream action="remove" target="new_article"></turbo-stream>"#),
    (r#"turbo_stream.replace_all(".x") { "m" }"#, r#"<turbo-stream action="replace" targets=".x"><template>m</template></turbo-stream>"#),
    (r#"turbo_stream.remove_all(record)"#, r##"<turbo-stream action="remove" targets="#article_ID"></turbo-stream>"##),
    (r#"turbo_stream.remove_all([record, part])"#, r##"<turbo-stream action="remove" targets="#given_article_ID"></turbo-stream>"##),
    (
        r#"turbo_stream.action(:highlight, "x", partial: "helpers/marked", locals: { mark: "m" })"#,
        "<turbo-stream action=\"highlight\" target=\"x\"><template><u>m</u>\n</template></turbo-stream>",
    ),
    (r#"turbo_stream.remove_all(dom_id(record))"#, r#"<turbo-stream action="remove" targets="article_ID"></turbo-stream>"#),
    (r#"turbo_stream.action_all(:remove, ".row", "unused")"#, r#"<turbo-stream action="remove" targets=".row"></turbo-stream>"#),
];

pub fn overlay() -> emit_and_run::Overlay {
    let cases = || FRAMES.iter().chain(SOURCES).chain(STREAMS);
    let mut view = "<% record = @article %><% titled = @article %><% draft = Article.new %><% part = @named.downcase %><% named = @named %>\n".to_string();
    let mut expected = String::new();
    for (i, (call, answer)) in cases().enumerate() {
        view.push_str(&format!("[{i}]<%= {call} %>[/{i}]\n"));
        expected.push_str(&format!("    {},\n", format!("{answer:?}").replace("article_ID", "article_#{id}").replace("/articles/ID", "/articles/#{id}").replace("#article_#{id}", "\\#article_#{id}").replace("TITLE", "#{articles(:one).title}")));
    }
    let test = format!(
        r##"require "test_helper"

class HelpersControllerTest < ActionDispatch::IntegrationTest
  test "each call" do
    id = articles(:one).id
    expected = [
{expected}    ]
    get helpers_url(id: id)
    expected.each_with_index do |answer, i|
      written = response.body.split("[#{{i}}]").last.to_s.split("[/#{{i}}]").first.to_s
      assert_equal answer, written.gsub(/--[0-9a-f]{{64}}/, "")
    end
  end
end
"##
    );
    emit_and_run::real_blog()
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  resources :helpers, only: %i[index]\n")
        .write("app/controllers/helpers_controller.rb", "class HelpersController < ApplicationController\n  def index\n    @article = Article.find(params[:id])\n    @named = \"Given\"\n  end\nend\n")
        .write("app/views/helpers/_boxed.html.erb", "<p><%= yield %></p>\n")
        .write("app/views/helpers/_marked.html.erb", "<u><%= mark %></u>\n")
        .write("app/views/articles/_article.html.erb", "<h2><%= article.title %></h2>\n")
        .write("app/views/helpers/index.html.erb", &view)
        .write(TEST, &test)
}
