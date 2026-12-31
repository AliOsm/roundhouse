use super::emit_and_run;
use roundhouse::project::BuildTarget;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("app/views/articles/show.html.erb", "  <%= render @article.comments %>\n", "  <%= render @article.comments %>\n  <%= render \"comments/bell\", article: @article %>\n")
        .write(
            "app/views/comments/_bell.html.erb",
            r##"<%= turbo_frame_tag dom_id(article, :notes), src: article_path(article), data: { turbo_frame_url_param: article_comments_path(article) } do %>
  <p><%= article.title %></p>
<% end %>
"##,
        )
}

/// The options of a frame written out in the page hold URLs as a link does: campfire's bell asks for
/// `/rooms/1/involvement`. The partial is another model's, as there: a later pass knows a record of its own model.
/// CRuby's helpers take the record itself, so only the emitted call shows it.
#[test]
fn a_frames_options_pass_a_records_id_to_a_route_helper() {
    let run = app().run_ruby(
        r##"
article = Article.create!(title: "First", body: "A body long enough.")
html = Views::Comments.bell(nil, nil, nil, article)
raise html unless html.include?(%(src="/articles/#{article.id}")) && html.include?(%(data-turbo-frame-url-param="/articles/#{article.id}/comments"))
puts "frame ok"
"##,
    );
    run.assert_passes();
    assert!(run.stdout.contains("frame ok"), "{}", run.stdout);
    let (tree, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:?}");
    let view = std::fs::read_to_string(tree.join("app/views/comments/_bell.rb")).expect("the partial");
    for call in ["RouteHelpers.article_path(article.id)", "RouteHelpers.article_comments_path(article.id)"] {
        assert!(view.contains(call), "{call}\n{view}");
    }
}

/// Attributes splatted in were written as a call no emitted view answers. turbo-rails merges the id over them.
#[test]
fn a_frame_takes_splatted_attributes() {
    let view = r##"<% a = { class: "c", id: "no", data: { turbo_action: "advance" } } %>
<%= turbo_frame_tag "x", **a do %><b><%= params[:q] %></b><% end %>
<%= turbo_frame_tag "x", :y, **a %>
<%= turbo_frame_tag @articles.first, :card, target: "_top", **a do %>z<% end %>
"##;
    let test = r##"require "test_helper"

class ArticlesControllerTest < ActionDispatch::IntegrationTest
  test "frames" do
    Article.destroy_all
    article = Article.create!(title: "First", body: "A body long enough.")
    get "/articles", params: { q: "<i>" }
    frames = response.body.scan(/<turbo-frame.*?<\/turbo-frame>/)
    assert_equal [
      '<turbo-frame class="c" id="x" data-turbo-action="advance"><b>&lt;i&gt;</b></turbo-frame>',
      '<turbo-frame class="c" id="x_y" data-turbo-action="advance"></turbo-frame>',
      %(<turbo-frame target="_top" class="c" id="card_article_#{article.id}" data-turbo-action="advance">z</turbo-frame>)
    ], frames
  end
end
"##;
    emit_and_run::real_blog()
        .write("app/views/articles/index.html.erb", view)
        .write("test/controllers/articles_controller_test.rb", test)
        .run_test("test/controllers/articles_controller_test.rb")
        .assert_passes();
}
