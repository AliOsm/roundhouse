use super::find_a_list_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_model_finds_by_a_list() {
    app().run_test(TEST).assert_passes();
}

/// A class's own `find` answers what it says, and a record has no `each`.
#[test]
fn one_record_is_no_list() {
    for (model, call) in [
        ("class Book < ApplicationRecord\n  def self.find(key)\n    find_by!(title: key)\n  end\nend\n", "Book.find(params[:ids]).each { |book| book }"),
        ("class Book < ApplicationRecord\nend\n", "Book.find(1).each { |book| book }"),
    ] {
        let controller = format!("class BooksController < ApplicationController\n  def index\n    {call}\n    head :ok\n  end\n\n  def show\n    head :ok\n  end\nend\n");
        let (_emitted, errors) = app().write("app/models/book.rb", model).write("app/controllers/books_controller.rb", &controller).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("each")), "{call}: {errors:?}");
    }
}
