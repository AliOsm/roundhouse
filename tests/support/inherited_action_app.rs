//! Actions that a controller no route names gives the controllers that inherit from it. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :books, only: [:index, :show, :edit, :new] do\n    get :shelf, on: :collection\n  end\n  resources :maps, only: [:index, :show, :edit] do\n    get :shelf, on: :collection\n  end\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"books\" do |t|\n    t.string \"title\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/book.rb", "class Book < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/shelving_controller.rb", SHELVING)
        .write("app/controllers/books_controller.rb", "class BooksController < ShelvingController\n  def new\n  end\n\n  private\n\n  def heading\n    \"books\"\n  end\nend\n")
        .write("app/controllers/maps_controller.rb", "class MapsController < ShelvingController\n  private\n\n  def heading\n    \"maps\"\n  end\nend\n")
        .write("app/views/shelving/index.html.erb", "<h1>all</h1>\n")
        .write("app/views/shelving/show.html.erb", "<h2><%= @heading %> <%= @number %></h2>\n")
        .write("app/views/shelving/edit.html.erb", "<h3>edit</h3>\n")
        .write("app/views/books/new.html.erb", "<h4>new</h4>\n")
        .write("app/views/maps/index.html.erb", "<h1>maps</h1>\n")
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
end
"##;
