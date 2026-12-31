//! A class named by run-time data, from a controller, a model and a helper: a name put together with `+`, one the
//! request holds whole, the controller's own path, and a constant read off the class found.
//! Shared by `emit_and_run::constantize_anywhere` (ruby) and `spinel_toolchain::constantize_anywhere`.

use super::emit_and_run::{Overlay, empty_app};

const SCHEMA: &str = r##"ActiveRecord::Schema[8.1].define do
  create_table "books", force: :cascade do |t|
    t.string "title", null: false
  end

  create_table "papers", force: :cascade do |t|
    t.string "title", null: false
  end

  create_table "loans", force: :cascade do |t|
    t.string "fee_kind", null: false
    t.integer "days", null: false
  end
end
"##;

const ROUTES: &str = r##"Rails.application.routes.draw do
  resources :books, only: [:index, :show]
end
"##;

const FEE: &str = r##"module Fee
end
"##;

const DAILY: &str = r##"class Fee::Daily
  def initialize(days)
    @days = days
  end

  def total
    @days * 10
  end
end
"##;

const FLAT: &str = r##"class Fee::Flat
  def initialize(days)
    @days = days
  end

  def total
    50
  end
end
"##;

const LOAN: &str = r##"class Loan < ApplicationRecord
  def fee
    ("Fee::" + fee_kind.classify).constantize.new(days).total
  end

  def fee_or_none
    klass = ("Fee::" + fee_kind.classify).safe_constantize
    klass ? klass.new(days).total : 0
  end
end
"##;

const BOOK: &str = r##"class Book < ApplicationRecord
end
"##;

const PAPER: &str = r##"class Paper < ApplicationRecord
end
"##;

const HELPER: &str = r##"module BooksHelper
  def shelf_total(kind)
    kind.to_s.classify.constantize.count
  end
end
"##;

const CONTROLLER: &str = r##"class BooksController < ApplicationController
  def index
    @count = model.count
    @total = 0
    params[:kinds].to_s.split(",").each do |kind|
      found = kind.classify.constantize
      @total += found.count
    end
  end

  def show
    kind = params[:kind].to_s.classify.constantize
    @item = kind.find_by(id: params[:id])
  end

  private

  def model
    controller_path.classify.constantize
  end
end
"##;

const INDEX: &str = r##"<p id="count"><%= @count %></p>
<p id="total"><%= @total %></p>
<p id="papers"><%= shelf_total(:papers) %></p>
"##;

const SHOW: &str = r##"<p id="item"><%= @item ? @item.title : "none" %></p>
"##;

pub const TEST: &str = "test/controllers/books_controller_test.rb";
pub const LOANS: &str = "test/models/loan_test.rb";

const ANSWERS: &str = r##"require "test_helper"

class BooksControllerTest < ActionDispatch::IntegrationTest
  test "a controller and a helper pick the class the request names" do
    Book.create!(title: "Kokoro")
    Book.create!(title: "Botchan")
    paper = Paper.create!(title: "On Shelves")

    get "/books", params: { kinds: "books,papers" }
    assert_response :success
    assert_includes response.body, %(<p id="count">2</p>)
    assert_includes response.body, %(<p id="total">3</p>)
    assert_includes response.body, %(<p id="papers">1</p>)

    get "/books/#{paper.id}", params: { kind: "paper" }
    assert_includes response.body, %(<p id="item">On Shelves</p>)

    get "/books/0", params: { kind: "book" }
    assert_includes response.body, %(<p id="item">none</p>)
  end
end
"##;

const FEES: &str = r##"require "test_helper"

class LoanTest < ActiveSupport::TestCase
  test "a model picks the class a column names" do
    assert_equal 30, Loan.create!(fee_kind: "daily", days: 3).fee
    assert_equal 50, Loan.create!(fee_kind: "flat", days: 3).fee
    assert_equal 0, Loan.create!(fee_kind: "missing", days: 3).fee_or_none
    assert_equal 50, Loan.create!(fee_kind: "flat", days: 3).fee_or_none
    assert_raises(NameError) { Loan.create!(fee_kind: "missing", days: 3).fee }
  end
end
"##;

pub fn app() -> Overlay {
    empty_app()
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
        )
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write("db/schema.rb", SCHEMA)
        .write("config/routes.rb", ROUTES)
        .write("app/models/fee.rb", FEE)
        .write("app/models/fee/daily.rb", DAILY)
        .write("app/models/fee/flat.rb", FLAT)
        .write("app/models/loan.rb", LOAN)
        .write("app/models/book.rb", BOOK)
        .write("app/models/paper.rb", PAPER)
        .write("app/helpers/books_helper.rb", HELPER)
        .write("app/controllers/books_controller.rb", CONTROLLER)
        .write("app/views/books/index.html.erb", INDEX)
        .write("app/views/books/show.html.erb", SHOW)
        .write(TEST, ANSWERS)
        .write(LOANS, FEES)
}
