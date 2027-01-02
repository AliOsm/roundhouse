//! Partials named without a directory, in templates outside the directory of the controller that runs. The test passes on
//! Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :books, only: [:index, :show]\n  resources :rooms, only: [:index, :show]\n  get \"/shelving\", to: \"shelving#index\"\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"books\" do |t|\n    t.string \"title\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/book.rb", "class Book < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/shelving_controller.rb", "class ShelvingController < ApplicationController\n  def index\n  end\nend\n")
        .write("app/controllers/books_controller.rb", "class BooksController < ShelvingController\n  def show\n    @book = Book.find(params[:id])\n  end\nend\n")
        .write("app/controllers/rooms_controller.rb", "class RoomsController < ApplicationController\n  def index\n    render \"rooms/parts/list\"\n  end\n\n  def show\n  end\nend\n")
        .write("app/views/application/_foot.html.erb", "<i>foot</i>\n")
        .write("app/views/shelving/index.html.erb", "<h1><%= render \"heading\" %></h1>\n")
        .write("app/views/books/_heading.html.erb", "books\n")
        .write("app/views/books/show.html.erb", "<%= render \"books/parts/outer\", book: @book %>\n")
        .write("app/views/books/parts/_outer.html.erb", "<p id=\"in\"><%= render \"inner\", word: book.title %></p>\n<%= render partial: \"foot\" %>\n")
        .write("app/views/books/_inner.html.erb", "<b><%= word %></b>\n")
        .write("app/views/rooms/show.html.erb", "<%= render \"desks/card\" %>\n")
        .write("app/views/rooms/parts/list.html.erb", "<u><%= render \"badge\" %></u>\n")
        .write("app/views/rooms/_badge.html.erb", "room\n")
        .write("app/views/desks/_card.html.erb", "<em><%= render \"badge\" %></em>\n")
        .write("app/views/desks/_badge.html.erb", "desk\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/controllers/books_controller_test.rb";

const ANSWERS: &str = r##"require "test_helper"

class BooksControllerTest < ActionDispatch::IntegrationTest
  test "a name without a directory is looked up for the controller" do
    book = Book.create!(title: "w")
    get "/books/#{book.id}"
    assert_select "p#in b", text: "w", count: 1
    assert_select "i", text: "foot", count: 1
    get "/books"
    assert_select "h1", text: "books", count: 1
    get "/rooms/1"
    assert_select "em", text: "room", count: 1
    get "/rooms"
    assert_select "u", text: "room", count: 1
  end
end
"##;
