//! `render turbo_stream:` with each form of the builder a controller writes. The markup is turbo-rails 2.0.23's.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/lists_controller_test.rb";

pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  resources :lists, only: %i[show update] do\n    member do\n      get :redirect\n      get :many\n      get :partials\n      get :framed\n    end\n  end\n")
        .write("app/controllers/concerns/numbered.rb", "module Numbered\n  extend ActiveSupport::Concern\n\n  private\n\n  def next_number\n    @number = @number.to_i + 1\n  end\nend\n")
        .write(
            "app/controllers/lists_controller.rb",
            r##"class ListsController < ApplicationController
  include Numbered

  before_action { @article = Article.find(params[:id]) }

  def show
    respond_to do |format|
      format.turbo_stream { render turbo_stream: turbo_stream.update("list", "plain <b>text</b>") }
    end
  end

  def update
    render turbo_stream: turbo_stream.update("list", html: "<")
  end

  def redirect
    render turbo_stream: turbo_stream.action(:redirect, target_url)
  end

  def many
    note = "a < b"
    render turbo_stream: [
      turbo_stream.remove(@article),
      turbo_stream.append("notes") { helpers.tag.p(note) },
      turbo_stream.update_all(".count", "#{next_number}/#{next_number}"),
      turbo_stream.replace("row", partial: "row", locals: { article: @article }),
      turbo_stream.update(params[:slot], "x"),
      turbo_stream.append("t", html: "<i>")
    ], status: :created
  end

  def partials
    render turbo_stream: turbo_stream.replace([@article, :title], partial: "row", locals: { article: @article })
  end

  def framed
  end

  private

  def target_url
    article_path(@article)
  end
end
"##,
        )
        .write("app/views/lists/framed.html.erb", "<%= turbo_frame_tag @article, :part, src: \"/lists/1\" %><%= turbo_frame_tag \"a\", 1, loading: \"lazy\" %>\n")
        .write("app/views/lists/_row.html.erb", "<li><%= article.title %></li>\n")
        .write(
            TEST,
            r##"require "test_helper"

class ListsControllerTest < ActionDispatch::IntegrationTest
  setup { @article = articles(:one) }

  test "content of its own" do
    get list_url(@article, format: :turbo_stream)
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_equal %(<turbo-stream action="update" target="list"><template>plain <b>text</b></template></turbo-stream>), response.body
  end

  test "an action of the app's" do
    get redirect_list_url(@article, format: :turbo_stream)
    assert_equal %(<turbo-stream action="redirect" target="/articles/#{@article.id}"><template></template></turbo-stream>), response.body
  end

  test "from an action of the builder's own name" do
    patch list_url(@article, format: :turbo_stream)
    assert_equal %(<turbo-stream action="update" target="list"><template>&lt;</template></turbo-stream>), response.body
  end

  test "several" do
    get many_list_url(@article, format: :turbo_stream, slot: %(x"y))
    assert_response :created
    assert_equal [
      %(<turbo-stream action="remove" target="article_#{@article.id}"></turbo-stream>),
      %(<turbo-stream action="append" target="notes"><template><p>a &lt; b</p></template></turbo-stream>),
      %(<turbo-stream action="update" targets=".count"><template>1/2</template></turbo-stream>),
      %(<turbo-stream action="replace" target="row"><template><li>#{@article.title}</li>\n</template></turbo-stream>),
      %(<turbo-stream action="update" target="x&quot;y"><template>x</template></turbo-stream>),
      %(<turbo-stream action="append" target="t"><template>&lt;i&gt;</template></turbo-stream>)
    ].join, response.body.gsub("</turbo-stream>\n", "</turbo-stream>")
  end

  test "turbo-rails' own assertions" do
    get many_list_url(@article, format: :turbo_stream, slot: "here")
    slot = "here"
    assert_turbo_stream action: "remove", target: @article, status: :created
    assert_turbo_stream action: :append, target: "notes", status: 201 do
      assert_select "template p", text: "a < b"
    end
    assert_turbo_stream action: "update", target: slot, status: :created
    assert_turbo_stream action: "update", targets: ".count", status: :created
    assert_turbo_stream action: "append", count: 2, status: :created
    assert_no_turbo_stream action: "update", target: "elsewhere", status: :created
    assert_raises(Minitest::Assertion) { assert_turbo_stream action: "remove", target: "notes", status: :created }
    assert_raises(Minitest::Assertion) { assert_no_turbo_stream action: "append", target: "notes", status: :created }
    get framed_list_url(@article)
    assert_turbo_frame @article, :part, src: "/lists/1"
    assert_turbo_frame "a", 1, loading: "lazy"
    assert_no_turbo_frame "b"
  end

  test "a record and a prefix" do
    get partials_list_url(@article, format: :turbo_stream)
    assert_equal %(<turbo-stream action="replace" target="title_article_#{@article.id}"><template><li>#{@article.title}</li>\n</template></turbo-stream>), response.body
  end
end
"##,
        )
}
