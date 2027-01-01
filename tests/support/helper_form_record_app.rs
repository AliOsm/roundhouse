//! `form_with model: current_reader`, where the record is a `helper_method`: from a page and from a partial, beside a
//! partial whose own local has the helper's name. Run on Rails 8.1.4 too.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/reader.rb", "class Reader < ApplicationRecord\n  has_many :loans\n  accepts_nested_attributes_for :loans\nend\n")
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\n  belongs_to :reader\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/controllers/application_controller.rb", BASE)
        .write("app/controllers/desks_controller.rb", DESKS)
        .write("app/views/desks/page.html.erb", "<%= form_with model: current_reader, url: \"/x\" do |f| %><%= f.text_field :name %><%= f.submit %><% end %>\n")
        .write("app/views/desks/partial.html.erb", "<%= render \"form\" %>\n")
        .write("app/views/desks/_form.html.erb", "<% if current_reader.errors.any? %>bad<% end %><%= form_with model: current_reader, url: \"/x\" do |form| %><%= form.text_field :name %><%= form.fields_for :loans do |l| %><%= l.text_field :title %><% end %><% end %>\n")
        .write("app/views/desks/local.html.erb", "<%= render \"own\", current_reader: Reader.new(name: \"Own\") %>\n")
        .write("app/views/desks/_own.html.erb", "<%= form_with model: current_reader, url: \"/x\" do |f| %><%= f.text_field :name %><%= f.submit %><% end %>\n")
        .write("app/views/desks/once.html.erb", "<%= form_with model: next_reader, url: \"/x\" do |f| %><%= f.submit %><% end %>\n")
        .write("app/views/desks/twice.html.erb", "<%= form_with model: next_reader, url: \"/x\", method: (next_reader.persisted? ? :patch : :post) do |f| %><%= f.submit %><% end %>\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/page\", to: \"desks#page\"\n  get \"/partial\", to: \"desks#partial\"\n  get \"/local\", to: \"desks#local\"\n  get \"/once\", to: \"desks#once\"\n  get \"/twice\", to: \"desks#twice\"\nend\n")
        .write("test/controllers/desks_controller_test.rb", TEST)
}

const SCHEMA: &str = r##"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "readers", force: :cascade do |t|
    t.string "name"
  end
  create_table "loans", force: :cascade do |t|
    t.string "title"
    t.integer "reader_id"
  end
end
"##;

const BASE: &str = r##"class ApplicationController < ActionController::Base
  helper_method :current_reader, :next_reader

  def current_reader
    @current_reader ||= Reader.first
  end

  def next_reader
    @asked = @asked.to_i + 1
    @asked == 1 ? Reader.first : Reader.new(name: "Other")
  end
end
"##;

const DESKS: &str = r##"class DesksController < ApplicationController
  def page
  end

  def partial
  end

  def local
  end

  def once
  end

  def twice
  end
end
"##;

const TEST: &str = r##"require "test_helper"

class DesksControllerTest < ActionDispatch::IntegrationTest
  test "a page's form reads the helper's record" do
    Reader.create!(name: "Ann")
    get "/page"
    assert_includes response.body, "<input type=\"hidden\" name=\"_method\" value=\"patch\""
    assert_includes response.body, "<input type=\"text\" value=\"Ann\" name=\"reader[name]\" id=\"reader_name\""
    assert_includes response.body, "value=\"Update Reader\""
  end

  test "a partial's form reads the helper's record and its children" do
    reader = Reader.create!(name: "Ann")
    Loan.create!(reader: reader, title: "Dune")
    get "/partial"
    refute_includes response.body, "bad"
    assert_includes response.body, "<input type=\"text\" value=\"Ann\" name=\"reader[name]\" id=\"reader_name\""
    assert_includes response.body, "<input type=\"text\" value=\"Dune\" name=\"reader[loans_attributes][0][title]\" id=\"reader_loans_attributes_0_title\""
  end

  test "a helper that answers another record each time is asked once" do
    Reader.create!(name: "Ann")
    get "/once"
    assert_includes response.body, "<input type=\"hidden\" name=\"_method\" value=\"patch\""
    assert_includes response.body, "value=\"Update Reader\""
  end

  test "a helper the template calls twice is asked twice" do
    Reader.create!(name: "Ann")
    get "/twice"
    assert_includes response.body, "action=\"/x\""
    assert_includes response.body, "<input type=\"submit\" name=\"commit\""
    refute_includes response.body, "_method"
  end

  test "a local of the helper's name is the one read" do
    Reader.create!(name: "Ann")
    get "/local"
    assert_includes response.body, "<input type=\"text\" value=\"Own\" name=\"reader[name]\" id=\"reader_name\""
    assert_includes response.body, "value=\"Create Reader\""
    refute_includes response.body, "_method"
  end
end
"##;
