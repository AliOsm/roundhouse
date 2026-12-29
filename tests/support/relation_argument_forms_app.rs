//! What a call hands to a parameter it queries: either branch of a condition, and a has_many declared with a scope.
//! Expected values: Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/tern\", to: \"pages#tern\"\n  get \"/scoped\", to: \"pages#scoped\"\n  get \"/either\", to: \"pages#either\"\n  get \"/unsaved\", to: \"pages#unsaved\"\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/library.rb", LIBRARY)
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\n  belongs_to :library, optional: true\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/concerns/limits_rows.rb", LIMITS)
        .write("app/controllers/pages_controller.rb", PAGES)
        .write(TEST, REQUESTS)
}

pub const TEST: &str = "test/controllers/pages_controller_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "libraries" do |t|
    t.string "name"
  end

  create_table "loans" do |t|
    t.integer "library_id"
    t.string "reader"
  end
end
"##;

const LIBRARY: &str = r##"class Library < ApplicationRecord
  has_many :loans
  has_many :newest_loans, -> { order(id: :desc) }, class_name: "Loan"
  has_many :ann_loans, -> { where(reader: "ann").order(:id) }, class_name: "Loan"
  has_many :keyed_loans, -> { order(:id) }, class_name: "Loan", foreign_key: :library
end
"##;

const LIMITS: &str = r##"module LimitsRows
  extend ActiveSupport::Concern

  def limited(scope, column: :reader)
    return scope unless params[:only]
    scope.where(column => params[:only])
  end
end
"##;

const PAGES: &str = r##"class PagesController < ApplicationController
  include LimitsRows

  def tern
    rows = limited(params[:all] ? current_library.loans : current_library.loans.where(reader: "ann"))
    render plain: rows.order(:id).map(&:reader).join(",")
  end

  def scoped
    current_library.newest_loans.to_a
    names = limited(current_library.newest_loans, column: :reader).map(&:reader).join(",")
    render plain: "#{names} #{within?(current_library.ann_loans, params[:ids])}"
  end

  def either
    rows = limited(params[:new] ? current_library.newest_loans : current_library.ann_loans)
    render plain: rows.map(&:reader).join(",")
  end

  def unsaved
    fresh = Library.new(name: "New")
    render plain: "#{limited(fresh.newest_loans).count} #{limited(params[:x] ? fresh.ann_loans : fresh.loans).count} #{limited(fresh.keyed_loans).count}"
  end

  private

  def current_library
    @current_library ||= Library.first
  end

  def within?(scope, ids)
    ids = Array(ids).map(&:to_i).uniq
    scope.where(id: ids).count == ids.size
  end
end
"##;

const REQUESTS: &str = r##"require "test_helper"

class PagesControllerTest < ActionDispatch::IntegrationTest
  setup do
    Loan.delete_all
    Library.delete_all
    library = Library.create!(name: "One")
    other = Library.create!(name: "Two")
    @ann = library.loans.create!(reader: "ann")
    @bob = library.loans.create!(reader: "bob")
    @cat = library.loans.create!(reader: "ann")
    @far = other.loans.create!(reader: "ann")
    Loan.create!(reader: "ann")
  end

  def page(path)
    get path
    assert_response :success
    response.body
  end

  test "either branch of a condition is a relation" do
    assert_equal "ann,ann", page("/tern")
    assert_equal "ann,bob,ann", page("/tern?all=1")
    assert_equal "bob", page("/tern?all=1&only=bob")
  end

  test "an association keeps its scope, loaded or not" do
    assert_equal "ann,bob,ann true", page("/scoped")
    assert_equal "bob true", page("/scoped?only=bob&ids[]=#{@ann.id}&ids[]=#{@cat.id}")
    assert_equal "ann,bob,ann false", page("/scoped?ids[]=#{@bob.id}")
    assert_equal "ann,bob,ann false", page("/scoped?ids[]=#{@far.id}")
  end

  test "each branch keeps its own scope" do
    assert_equal "ann,ann", page("/either")
    assert_equal "ann,bob,ann", page("/either?new=1")
    assert_equal "bob", page("/either?new=1&only=bob")
  end

  test "an unsaved owner has none" do
    assert_equal "0 0 0", page("/unsaved?only=ann")
    assert_equal "0 0 0", page("/unsaved?only=ann&x=1")
  end
end
"##;
