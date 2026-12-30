//! A test's own helper methods, whose answers the analysis does not name.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"loans\" do |t|\n    t.string \"name\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", "class LoansController < ApplicationController\n  def index\n  end\nend\n")
        .write("app/views/loans/index.html.erb", "<p><b>one</b> <b>two</b></p>\n")
        .write(TEST, REQUESTS)
}

pub const TEST: &str = "test/controllers/loans_controller_test.rb";

const REQUESTS: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  def words
    response.body.scan(/<b>(.*?)<\/b>/).flatten
  end

  def picked(number)
    words[number]
  end

  def page
    get "/loans"
    words
  end

  test "a helper answers what its body does" do
    get "/loans"
    assert_equal %w[one two], words
    assert_equal "two", picked(1)
    assert_equal 2, page.size
  end

  test "a helper with no answer" do
    assert_nil nothing
  end

  private

  def nothing
    nil
  end
end
"##;
