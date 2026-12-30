//! `simple_format` called in a helper, and in a module a helper includes. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :books, only: :index\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"books\" do |t|\n    t.string \"title\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/book.rb", "class Book < ApplicationRecord\nend\n")
        .write("lib/formatting.rb", "module Formatting\n  def boxed(text) = simple_format(text, { class: \"box\" }, wrapper_tag: :div)\nend\n")
        .write("app/helpers/application_helper.rb", HELPER)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/books_controller.rb", "class BooksController < ApplicationController\n  def index\n    @books = Book.order(:id)\n  end\nend\n")
        .write("app/views/books/index.html.erb", "<% @books.each do |book| %><li><%= summary(book.title) %>|<%= boxed(book.title) %>|<%= summary(nil) %>|<%= label(book.title) %></li><% end %>\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/controllers/books_controller_test.rb";

const HELPER: &str = r##"module ApplicationHelper
  include Formatting

  def summary(text)
    simple_format(text)
  end

  # Its answer is markup, so what is built with it is not escaped again.
  def label(text)
    content_tag(:span, simple_format(h(text), class: "label"))
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class BooksControllerTest < ActionDispatch::IntegrationTest
  test "a text becomes paragraphs, without what is not allowed" do
    Book.create!(title: "One & <b>two</b><script>x</script>\nthree\n\nfour")
    get "/books"
    assert_response :success
    assert_includes response.body, "<li><p>One &amp; <b>two</b>x\n<br />three</p>\n\n<p>four</p>|"
    assert_includes response.body, "|<div class=\"box\">One &amp; <b>two</b>x\n<br />three</div>\n\n<div class=\"box\">four</div>|<p></p>|"
  end

  test "an escaped one keeps its marks as text" do
    Book.create!(title: "a < b")
    get "/books"
    assert_includes response.body, "|<span><p class=\"label\">a &lt; b</p></span></li>"
  end
end
"##;
