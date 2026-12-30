//! `with_options` around the validations of a model's subclass. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :papers, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/paper.rb", PAPER)
        .write("app/models/map_paper.rb", MAP_PAPER)
        .write("app/models/old_map_paper.rb", OLD_MAP_PAPER)
        .write("app/models/note_paper.rb", NOTE_PAPER)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/papers_controller.rb", "class PapersController < ApplicationController\n  def index\n    render plain: \"papers\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/paper_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "papers" do |t|
    t.string "type"
    t.string "title"
    t.string "author"
    t.string "shelf"
    t.string "stamp"
  end
end
"##;

const PAPER: &str = r##"class Paper < ApplicationRecord
  validates :title, presence: true
end
"##;

const MAP_PAPER: &str = r##"class MapPaper < Paper
  with_options length: { maximum: 5 } do
    validates :shelf
    with_options presence: true do
      validates :author
      validates :title, length: { maximum: 8 }
    end
  end

  with_options if: :stamped?, on: :update do |map|
    map.validates :stamp, format: { with: /\Aok/ }
    map.validates :shelf, presence: true, if: -> { author == "Ann" }
  end

  def stamped?
    stamp != "none"
  end
end
"##;

const OLD_MAP_PAPER: &str = r##"class OldMapPaper < MapPaper
  with_options absence: true do
    validates :stamp
  end
end
"##;

const NOTE_PAPER: &str = r##"class NotePaper < Paper
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class PaperTest < ActiveSupport::TestCase
  def errors_of(paper)
    paper.valid?
    paper.errors.full_messages
  end

  test "the options reach each call, and a call's own win" do
    assert_equal ["Author can't be blank"], errors_of(MapPaper.new(title: "Atlas"))
    assert_equal ["Shelf is too long (maximum is 5 characters)", "Author is too long (maximum is 5 characters)", "Title is too long (maximum is 8 characters)"],
      errors_of(MapPaper.new(title: "Long title", author: "Annabel", shelf: "third floor"))
    assert_equal [], errors_of(MapPaper.new(title: "12345678", author: "Ann"))
  end

  test "a condition and a context" do
    map = MapPaper.create!(title: "Atlas", author: "Bo", stamp: "no")
    assert_equal ["Stamp is invalid"], errors_of(map)
    map.stamp = "none"
    assert_equal [], errors_of(map)
    map.author = "Ann"
    assert_equal ["Shelf can't be blank"], errors_of(map)
  end

  test "a deeper subclass has them and its own" do
    assert_equal ["Author can't be blank", "Stamp must be blank"], errors_of(OldMapPaper.new(title: "Atlas", stamp: "ok"))
    assert_equal ["Author can't be blank"], errors_of(MapPaper.new(title: "Atlas", stamp: "ok"))
  end

  test "the parent and a sibling have none of them" do
    assert Paper.create!(title: "A very long title", shelf: "third floor").valid?
    assert NotePaper.create!(title: "A very long title", stamp: "no").valid?
    assert_equal ["Title can't be blank"], errors_of(NotePaper.new)
  end
end
"##;
