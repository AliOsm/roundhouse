//! A partial whose name a module already answers (`_name.html.erb`, `_hash.html.erb`), rendered each way a partial is.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/named_controller_test.rb";

pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  resources :named, only: %i[index show]\n")
        .write(
            "app/controllers/named_controller.rb",
            "class NamedController < ApplicationController\n  def index\n    @articles = Article.order(:id)\n  end\n\n  def show\n    render partial: \"articles/name\", locals: { article: Article.find(params[:id]) }\n  end\nend\n",
        )
        .write("app/views/articles/_name.html.erb", "<b><%= article.title %></b>\n")
        .write("app/views/articles/_hash.html.erb", "<i><%= article.id %><%= mark %></i>\n")
        .write(
            "app/views/named/index.html.erb",
            "<% @articles.each do |article| %><%= render \"articles/name\", article: article %><%= render partial: \"articles/hash\", locals: { article: article, mark: \"!\" } %><% end %>\n",
        )
        .write(
            "test/controllers/named_controller_test.rb",
            r##"require "test_helper"

class NamedControllerTest < ActionDispatch::IntegrationTest
  test "each render" do
    article = articles(:one)
    get named_index_url
    assert_includes response.body, "<b>#{article.title}</b>\n<i>#{article.id}!</i>\n"
    get named_url(article)
    assert_equal "<b>#{article.title}</b>\n", response.body
    assert_equal "Article", Article.name
  end
end
"##,
        )
}
