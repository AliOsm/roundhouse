use super::emit_and_run::empty_app;
use roundhouse::project::BuildTarget;

#[test]
fn probe() {
    for call in ["<%= gild @book %>", "<%= gild %>", "<%= gild(@book, size: 1) %>", "<% gild @book %>", "<%= gild @book do %>x<% end %>", "<% if gild?(@book) %>x<% end %>", "<%= link_to gild(@book), \"/\" %>", "<%= gild(@book).upcase %>", "<%= tag.p gild(@book) %>", "<%= raw gild(@book) %>", "<% n = gild(@book) %><%= n %>", "<%= [1].map { |x| gild(x) }.join %>"] {
        let (tree, errors) = empty_app()
            .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :books, only: :index\nend\n")
            .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"books\" do |t|\n    t.string \"title\"\n  end\nend\n")
            .write("app/models/book.rb", "class Book < ApplicationRecord\nend\n")
            .write("app/controllers/books_controller.rb", "class BooksController < ApplicationController\n  def index\n    @book = Book.first\n  end\nend\n")
            .write("app/views/books/index.html.erb", call)
            .emit(BuildTarget::Ruby);
        if call.starts_with("<% gild @book") { println!("{}", std::fs::read_to_string(tree.join("app/views/books/index.html.rb")).unwrap_or_else(|e| e.to_string())); }
        println!("{call} => {errors:?}");
    }
}
