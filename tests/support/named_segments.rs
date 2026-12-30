//! A route's segments given by name, in a test and through `Rails.application.routes.url_helpers`, as Rails takes them.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/shelves_controller_test.rb";

pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  resources :shelves, only: :show do\n    resources :books, only: :show\n  end\n")
        .write("app/controllers/shelves_controller.rb", "class ShelvesController < ApplicationController\n  def show\n    redirect_to shelf_book_url(id: 2, shelf_id: params[:id])\n  end\nend\n")
        .write("app/controllers/books_controller.rb", "class BooksController < ApplicationController\n  def show\n    head :ok\n  end\nend\n")
        .write(
            "app/services/shelver.rb",
            "class Shelver\n  def self.at(id)\n    [Rails.application.routes.url_helpers.shelf_path(id: id), Rails.application.routes.url_helpers.shelf_book_path(id: 9, shelf_id: id, page: 3)]\n  end\nend\n",
        )
        .write(
            "test/controllers/shelves_controller_test.rb",
            r##"require "test_helper"

class ShelvesControllerTest < ActionDispatch::IntegrationTest
  test "segments by name" do
    get shelf_url(id: 7)
    assert_redirected_to shelf_book_url(id: 2, shelf_id: 7)
    assert_redirected_to shelf_book_url(7, id: 2)
    get shelf_book_url(shelf_id: 7, id: 2)
    assert_response :ok
    assert_equal "/shelves/7", shelf_path(id: 7)
    assert_equal "/shelves/7/books/2?page=3", shelf_book_path(id: 2, shelf_id: 7, page: 3)
  end

  test "through the url helpers" do
    assert_equal ["/shelves/5", "/shelves/5/books/9?page=3"], Shelver.at(5)
  end
end
"##,
        )
}
