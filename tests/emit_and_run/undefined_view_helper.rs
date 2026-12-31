//! A template's call of a helper nothing defines was emitted as written, with no word of it: the page raised NameError as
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
        "<% jb_local_title = gild %><%= jb_local_title %>",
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

/// A partial nothing renders was given none of its locals, and Rails never reads it either. One another page leads to is.
#[test]
fn a_partial_nothing_renders_is_not() {
    let with = |index: &str, called: &str| {
        let (_, errors) = app(index)
            .write("app/views/books/_spine.html.erb", "<b><%= gild %></b><%= render \"books/label\" %>")
            .write("app/views/books/_label.html.erb", "<i><%= gilded %></i>")
            .emit(BuildTarget::Ruby);
        errors.into_iter().filter(|e| e.contains(&format!("the view calls `{called}"))).count()
    };
    assert_eq!(with("<p>x</p>", "gild"), 0);
    assert_eq!(with("<%= render \"books/spine\" %>", "gild"), 2);
// A partial named as the page renders is not found: that call is the one that fails.
    assert_eq!(with("<% %w[label].each do |name| %><%= render \"books/#{name}\" %><% end %>", "render`"), 1);
}

/// Those right under `app/views` are methods of `Views` itself.
#[test]
fn a_top_level_template_is_read_too() {
    let with = |index: &str| {
        let controller = format!("class BooksController < ApplicationController\n  def index\n    {index}\n  end\nend\n");
        let app = app("<p>x</p>").write("app/controllers/books_controller.rb", &controller).write("app/views/missing.html.erb", "<%= gild %>");
        app.emit(BuildTarget::Ruby).1.into_iter().filter(|e| e.contains("the view calls `gild`")).count()
    };
    assert_eq!(with("render \"/missing\""), 1);
    assert_eq!(with("render template: \"missing\""), 1);
    assert_eq!(with("render :index"), 0);
}

/// The url Active Storage's own engine names was written without the module that holds it.
#[test]
fn the_direct_uploads_urls_are_answered() {
    let test = "require \"test_helper\"\n\nclass BooksControllerTest < ActionDispatch::IntegrationTest\n  test \"shown\" do\n    get \"/books\"\n    assert_includes response.body, \"<p>/rails/active_storage/direct_uploads http://www.example.com/rails/active_storage/direct_uploads</p>\"\n  end\nend\n";
    app("<p><%= rails_direct_uploads_path %> <%= rails_direct_uploads_url %></p>")
        .write("test/controllers/books_controller_test.rb", test)
        .run_test("test/controllers/books_controller_test.rb")
        .assert_passes();
}

/// A splatted frame that would come out without its attributes, or with another id than turbo-rails gives it.
#[test]
fn a_frame_not_written_as_turbo_rails_does_is_reported() {
    for view in [
        "<% a = { class: \"c\" } %><% f = turbo_frame_tag(\"x\", **a) %><%= f %>",
        "<% s = [1] %><%= turbo_frame_tag bound(@book), **s.to_h { |n| [:lang, n.to_s] } %>",
        "<% a = { src: @book } %><%= turbo_frame_tag \"x\", **a %>",
        "<% a = { class: \"c\" } %><%= turbo_frame_tag @book, **a %>",
        "<% a = { class: \"c\" } %><%= turbo_frame_tag(\"x\", **a) { \"in\" } %>",
    ] {
        let errors = app(view).emit(BuildTarget::Ruby).1;
        assert_eq!(errors.iter().filter(|e| e.contains("the view calls `turbo_frame_tag`")).count(), 1, "{view}: {errors:?}");
    }
}
