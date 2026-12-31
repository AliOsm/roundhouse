//! `local_assigns` used whole: handed on to another partial, twice over, read as a Hash, and `dig` for one local.
//! The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/controllers/books_controller_test.rb";

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", ROUTES)
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/book.rb", "class Book < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/books_controller.rb", "class BooksController < ApplicationController\n  def index\n    @books = Book.order(:id)\n  end\nend\n")
        .write("app/views/books/index.html.erb", INDEX)
        .write("app/views/books/_line.html.erb", LINE)
        .write("app/views/books/_title.html.erb", TITLE)
        .write("app/views/books/_mark.html.erb", MARK)
        .write("app/views/books/_span.html.erb", SPAN)
        .write("app/views/books/_badge.html.erb", BADGE)
        .write(TEST, ANSWERS)
}

const ROUTES: &str = r##"Rails.application.routes.draw do
  resources :books, only: [:index]
end
"##;

const SCHEMA: &str = r##"ActiveRecord::Schema[8.1].define do
  create_table "books", force: :cascade do |t|
    t.string "title", null: false
  end
end
"##;

const INDEX: &str = r##"<% @books.each do |book| %>
<%= render partial: "books/line", locals: { book: book, label: "New" } %>
<% end %>
<%= render "books/line", book: @books.first, label: "Old" %>
<%= render "span", span: { from: 1, to: 9 } %>
<%= render "span", note: "open" %>
<%= render "badge", wide: true, book: @books.first %>
"##;

// The local assigned below keeps nothing from what is handed on.
const LINE: &str = r##"<% label = label.upcase %>
<div class="line" data-label="<%= label %>"><%= render partial: "books/title", locals: local_assigns %></div>
"##;

const TITLE: &str = r##"<b><%= book.title %></b> <%= render "books/mark", local_assigns %> <u><%= local_assigns.size %></u>
"##;

const MARK: &str = r##"<i><%= label %>/<%= local_assigns.keys.join(",") %></i>
"##;

const SPAN: &str = r##"<% range = local_assigns.dig(:span) %>
<p><%= range ? "#{range[:from]}-#{range[:to]}" : "none" %></p>
"##;

const BADGE: &str = r##"<em><%= local_assigns.keys.join(",") %> <%= local_assigns.dig("wide").inspect %> <%= local_assigns.dig(:wide).inspect %><% [1].each do |book| %> <%= book %>/<%= local_assigns.dig(:book).title %>/<%= local_assigns[:book].title %>/<%= local_assigns.values.last.title %><% end %></em>
"##;

const ANSWERS: &str = r##"require "test_helper"

class BooksControllerTest < ActionDispatch::IntegrationTest
  test "the locals a partial was given go on to the next as they were given" do
    Book.create!(title: "Kokoro")
    Book.create!(title: "Botchan")
    get "/books"
    assert_response :success
    lines = response.body.scan(/<div class="line".*?<\/div>/m).map { |l| l.gsub(/\s+/, " ").gsub(" </div>", "</div>") }
    assert_equal [
      %(<div class="line" data-label="NEW"><b>Kokoro</b> <i>New/book,label</i> <u>2</u></div>),
      %(<div class="line" data-label="NEW"><b>Botchan</b> <i>New/book,label</i> <u>2</u></div>),
      %(<div class="line" data-label="OLD"><b>Kokoro</b> <i>Old/book,label</i> <u>2</u></div>)
    ], lines
    assert_equal ["<p>1-9</p>", "<p>none</p>"], response.body.scan(/<p>.*?<\/p>/)
    assert_equal ["<em>wide,book nil true 1/Kokoro/Kokoro/Kokoro</em>"], response.body.scan(/<em>.*?<\/em>/)
  end
end
"##;
