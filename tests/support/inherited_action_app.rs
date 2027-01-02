//! Actions that a controller no route names gives the controllers that inherit from it. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/shelving/stock\", to: \"shelving#stock\"\n  get \"/books/stock\", to: \"books#stock\"\n  get \"/maps/stock\", to: \"maps#stock\"\n  get \"/books/about\", to: \"books#about\"\n  get \"/maps/about\", to: \"maps#about\"\n  get \"/books/terms\", to: \"books#terms\"\n  get \"/maps/terms\", to: \"maps#terms\"\n  resources :books, only: [:index, :show, :edit, :new] do\n    get :shelf, on: :collection\n  end\n  resources :maps, only: [:index, :show, :edit] do\n    get :shelf, on: :collection\n  end\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"books\" do |t|\n    t.string \"title\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/book.rb", "class Book < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\n  def about\n    @heading = \"about\"\n  end\n\n  def terms\n    @heading = \"terms\"\n  end\nend\n")
        .write("app/controllers/shelving_controller.rb", SHELVING)
        .write("app/controllers/books_controller.rb", "class BooksController < ShelvingController\n  def new\n  end\n\n  private\n\n  def heading\n    \"books\"\n  end\nend\n")
        .write("app/controllers/maps_controller.rb", "class MapsController < ShelvingController\n  private\n\n  def heading\n    \"maps\"\n  end\nend\n")
        .write("app/views/shelving/index.html.erb", "<h1>all</h1>\n")
        .write("app/views/shelving/show.html.erb", "<h2><%= @heading %> <%= @number %></h2>\n")
        .write("app/views/shelving/edit.html.erb", "<h3>edit</h3>\n")
        .write("app/views/books/new.html.erb", "<h4>new</h4>\n")
        .write("app/views/maps/index.html.erb", "<h1>maps</h1>\n")
        .write("app/views/books/stock.html.erb", "<h6>stock <%= @heading %></h6>\n")
        .write("app/views/application/terms.html.erb", "<h6>all <%= @heading %></h6>\n")
        .write("app/views/maps/terms.html.erb", "<h6>maps <%= @heading %></h6>\n")
        .write("app/views/books/about.html.erb", "<h6><%= @heading %></h6>\n")
        .write("app/views/books/shelf.html.erb", "<h5>books <%= @heading %></h5>\n")
        .write("app/views/maps/shelf.html.erb", "<h5>maps <%= @heading %></h5>\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/controllers/books_controller_test.rb";

const SHELVING: &str = r##"class ShelvingController < ApplicationController
  def index
  end

  def show
    @heading = heading
    @number = params[:id].to_i + 1
  end

  def edit
    return redirect_to("/books") if params[:id] == "0"
  end

  def shelf
    @heading = "lower"
  end

  def stock
    @heading = "books"
    response.set_header("X-Stock", "1")
  end

  private

  def heading
    "shelving"
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class BooksControllerTest < ActionDispatch::IntegrationTest
  test "an inherited action renders" do
    get "/books"
    assert_response :success
    assert_select "h1", text: "all", count: 1
    get "/maps"
    assert_select "h1", text: "maps", count: 1
    get "/books/4"
    assert_select "h2", text: "books 5", count: 1
    get "/maps/1"
    assert_select "h2", text: "maps 2", count: 1
    get "/books/0/edit"
    assert_redirected_to "/books"
    get "/maps/3/edit"
    assert_select "h3", text: "edit", count: 1
    get "/books/shelf"
    assert_select "h5", text: "books lower", count: 1
    get "/maps/shelf"
    assert_select "h5", text: "maps lower", count: 1
    get "/books/new"
    assert_select "h4", text: "new", count: 1
  end

  test "a template only one of them has is its own" do
    get "/books/stock", xhr: true
    assert_response :success
    assert_select "h6", text: "stock books", count: 1
    ["/shelving/stock", "/maps/stock"].each do |path|
      get path, xhr: true
      assert_response :no_content
      assert_equal "1", response.headers["X-Stock"]
      assert_equal "", response.body
    end
  end

  test "an action of the application's controller renders" do
    get "/books/about"
    assert_response :success
    assert_select "h6", text: "about", count: 1
    get "/maps/about", xhr: true
    assert_response :no_content
    get "/books/terms"
    assert_select "h6", text: "all terms", count: 1
    get "/maps/terms"
    assert_select "h6", text: "maps terms", count: 1
  end
end
"##;
