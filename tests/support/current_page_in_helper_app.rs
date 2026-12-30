//! `current_page?` in an `app/helpers` method, and with `check_parameters:`. Expected answers: Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  root \"loans#index\"\n  resources :loans\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"loans\" do |t|\n    t.string \"name\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\nend\n")
        .write("app/helpers/loans_helper.rb", HELPER)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", CONTROLLER)
        .write("app/views/loans/new.html.erb", PAGE)
        .write(TEST, REQUESTS)
}

pub const TEST: &str = "test/controllers/loans_controller_test.rb";

const CONTROLLER: &str = r##"class LoansController < ApplicationController
  def index
    render plain: "index"
  end

  def new
  end

  def create
    render :new
  end
end
"##;

const HELPER: &str = r##"module LoansHelper
  def here?(path)
    current_page?(path)
  end

  def exactly?(path)
    current_page?(path, check_parameters: true)
  end

  def menu_class(item)
    return current_page?(item[:route], check_parameters: true) ? "exact" : "other" if item[:strict]
    current_page?(item[:route]) || current_page?(root_path) ? "active" : "idle"
  end
end
"##;

const PAGE: &str = r##"<p><%= here?("/loans/new") %> <%= here?("/loans/new/") %> <%= here?("/loans/new?a=1") %> <%= here?("/loans") %> <%= here?("http://www.example.com/loans/new") %></p>
<p><%= exactly?("/loans/new") %> <%= exactly?("/loans/new?a=1") %></p>
<p><%= menu_class(route: "/loans/new") %>,<%= menu_class(route: "/loans") %>,<%= menu_class(route: "/loans/new", strict: true) %></p>
<p><%= current_page?("/loans/new", check_parameters: true) %> <%= current_page?("/loans/new?a=1", check_parameters: true) %></p>
"##;

const REQUESTS: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  test "the page itself" do
    get "/loans/new"
    assert_equal ["true true false false true", "true false", "active,idle,exact", "true false"], response.body.scan(/<p>(.*?)<\/p>/).flatten
  end

  test "with a query" do
    get "/loans/new?a=1"
    assert_equal ["true true true false true", "false true", "active,idle,other", "false true"], response.body.scan(/<p>(.*?)<\/p>/).flatten
  end

  test "a request that is no GET" do
    post "/loans"
    assert_equal ["false false false false false", "false false", "idle,idle,other", "false false"], response.body.scan(/<p>(.*?)<\/p>/).flatten
  end
end
"##;
