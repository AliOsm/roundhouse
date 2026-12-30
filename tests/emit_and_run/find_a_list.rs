use super::find_a_list_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_model_finds_by_a_list() {
    app().run_test(TEST).assert_passes();
}

/// A class's own `find` answers what it says, a record has no `each`, and a splat may give one id.
#[test]
fn one_record_is_no_list() {
    for (model, call) in [
        ("class Book < ApplicationRecord\n  def self.find(key)\n    find_by!(title: key)\n  end\nend\n", "Book.find(params[:ids]).each { |book| book }"),
        ("class Book < ApplicationRecord\nend\n", "Book.find(1).each { |book| book }"),
        ("class Book < ApplicationRecord\nend\n", "Book.find(*params[:ids]).each { |book| book }"),
        ("class Book < ApplicationRecord\nend\n", "Shelf.find(1).books.find(*params[:ids]).each { |book| book }"),
    ] {
        let controller = format!("class BooksController < ApplicationController\n  def index\n    {call}\n    head :ok\n  end\n\n  def show\n    head :ok\n  end\nend\n");
        let (_emitted, errors) = app().write("app/models/book.rb", model).write("app/controllers/books_controller.rb", &controller).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("each")), "{call}: {errors:?}");
    }
}

/// The test passes on Rails 8.1.4.
#[test]
fn a_stubbed_find_is_asked() {
    let test = r##"require "test_helper"
require "minitest/mock"

class BookTest < ActiveSupport::TestCase
  test "the stub answers while it stands" do
    book = Book.create!(title: "a")
    Book.stub(:find, [Book.new(title: "stubbed")]) { assert_equal ["stubbed"], Book.titles_or_none([book.id]) }
    assert_equal ["a"], Book.titles_or_none([book.id])
  end
end
"##;
    app().write("test/models/book_test.rb", test).run_test("test/models/book_test.rb").assert_passes();
}

/// An instance's own `find` answers what it says.
#[test]
fn an_instance_method_named_find_is_its_own() {
    let model = "class Book < ApplicationRecord\n  def find(ids)\n    \"found #{ids.size}\"\n  end\n\n  def self.told = Book.new.find([1]).upcase\nend\n";
    let controller = "class BooksController < ApplicationController\n  def index\n    render plain: Book.told\n  end\n\n  def show\n    head :ok\n  end\nend\n";
    let (_emitted, errors) = app().write("app/models/book.rb", model).write("app/controllers/books_controller.rb", controller).emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:?}");
}
