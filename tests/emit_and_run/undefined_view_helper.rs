//! A template's call of a helper nothing defines was emitted as written, with no word of it: the page raised NoMethodError as
//! it rendered, as it does on Rails.

use super::emit_and_run::{Overlay, empty_app};
use roundhouse::project::BuildTarget;

fn app(view: &str) -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :books, only: :index\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"books\" do |t|\n    t.string \"title\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/models/book.rb", "class Book < ApplicationRecord\nend\n")
        .write("app/controllers/books_controller.rb", "class BooksController < ApplicationController\n  def index\n    @book = Book.new(title: \"A\")\n  end\nend\n")
        .write("app/helpers/books_helper.rb", "module BooksHelper\n  def bound(book)\n    \"[#{book.title}]\"\n  end\nend\n")
        .write("app/views/books/index.html.erb", view)
}

fn errors(view: &str, target: BuildTarget) -> Vec<String> {
    app(view)
        .emit(target)
        .1
        .into_iter()
        .filter(|e| e.contains("the view calls `gild"))
        .collect()
}

#[test]
fn a_call_nothing_answers_is_reported_however_it_is_written() {
    for view in [
        "<%= gild @book %>",
        "<%= gild %>",
        "<%= gild(@book, size: 1) %>",
        "<% gild @book %>",
        "<%= gild @book do %>x<% end %>",
        "<% if gild?(@book) %>x<% end %>",
        "<%= link_to gild(@book), \"/\" %>",
        "<%= gild(@book).upcase %>",
        "<%= tag.p gild(@book) %>",
        "<%= raw gild(@book) %>",
        "<% n = gild(@book) %><%= n %>",
        "<%= [1].map { |x| gild(x) }.join %>",
    ] {
        for target in [BuildTarget::Ruby, BuildTarget::Spinel] {
            assert_eq!(errors(view, target).len(), 1, "{view} on {target:?}");
        }
    }
}

/// What a page asks about first, or reads as a local, is no call of it.
#[test]
fn a_guarded_call_a_local_and_the_app_s_helper_are_not() {
    let view = "<% if respond_to?(:gild) %><%= gild(@book) %><% end %><% gild = \"g\" %><p><%= gild %><%= bound(@book) %></p>";
    let test = "require \"test_helper\"\n\nclass BooksControllerTest < ActionDispatch::IntegrationTest\n  test \"shown\" do\n    get \"/books\"\n    assert_includes response.body, \"<p>g[A]</p>\"\n  end\nend\n";
    app(view)
        .write("test/controllers/books_controller_test.rb", test)
        .run_test("test/controllers/books_controller_test.rb")
        .assert_passes();
}
