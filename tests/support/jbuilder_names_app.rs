//! `json.extract!` and its like, given names that the template counts out. The expected JSON is jbuilder 2.15.1's.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :shelves, only: [:index, :show], defaults: { format: :json }\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/shelf.rb", "class Shelf < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/shelves_controller.rb", "class ShelvesController < ApplicationController\n  def index\n    @shelves = Shelf.order(:id)\n  end\n\n  def show\n    @shelf = Shelf.find(params[:id])\n  end\nend\n")
        .write("app/views/shelves/index.json.jbuilder", "json.array!(@shelves, :label, *(1...3).to_a.map { |n| \"room#{n}\".to_sym })\n")
        .write("app/views/shelves/show.json.jbuilder", SHOW)
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/controllers/shelves_controller_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "shelves" do |t|
    t.string "label"
    t.integer "room1"
    t.integer "room2"
    t.integer "room3"
  end
end
"##;

const SHOW: &str = r##"json.all do
  json.extract!(@shelf, :label, *Array.new(3) { |i| "room#{i + 1}".to_sym })
end
json.some do
  json.extract! @shelf,
                *1.upto(2).map { |i| "room#{i}".to_sym }.flatten,
                *%i[label room1]
end
json.short do
  json.(@shelf, *2.times.map { |i| :"room#{3 - i}" })
end
json.strings do
  json.extract! @shelf, *(1..2).map { |i| "room" + i.to_s }
end
json.none do
  json.extract! @shelf, :label, *Array.new(0) { |i| "room#{i}".to_sym }
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class ShelvesControllerTest < ActionDispatch::IntegrationTest
  test "names counted out in the template" do
    shelf = Shelf.create!(label: "a", room1: 1, room2: 2)
    get "/shelves/#{shelf.id}"
    assert_equal '{"all":{"label":"a","room1":1,"room2":2,"room3":null},"some":{"room1":1,"room2":2,"label":"a"},"short":{"room3":null,"room2":2},"strings":{"room1":1,"room2":2},"none":{"label":"a"}}', response.body
    get "/shelves"
    assert_equal '[{"label":"a","room1":1,"room2":2}]', response.body
  end
end
"##;
