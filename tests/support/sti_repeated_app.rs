//! A subclass that writes its parent's associations again, over a table with no `type`. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :papers, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/shelf.rb", SHELF)
        .write("app/models/desk.rb", DESK)
        .write("app/models/reader.rb", READER)
        .write("app/models/mark.rb", MARK)
        .write("app/models/paper.rb", PAPER)
        .write("app/models/slip.rb", SLIP)
        .write("app/models/long_slip.rb", LONG_SLIP)
        .write("app/models/map_paper.rb", MAP_PAPER)
        .write("app/models/old_map_paper.rb", OLD_MAP_PAPER)
        .write("app/models/note_paper.rb", NOTE_PAPER)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/papers_controller.rb", "class PapersController < ApplicationController\n  def index\n    render plain: \"papers\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/paper_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "shelves" do |t|
    t.string "name"
    t.datetime "updated_at"
  end

  create_table "desks" do |t|
    t.string "name"
  end

  create_table "papers" do |t|
    t.string "title"
    t.integer "shelf_id"
    t.integer "desk_id"
    t.integer "reader_id"
  end

  create_table "slips" do |t|
    t.integer "shelf_id"
  end

  create_table "readers" do |t|
    t.string "name"
  end

  create_table "marks" do |t|
    t.string "text"
    t.string "markable_type"
    t.integer "markable_id"
  end
end
"##;

const SHELF: &str = r##"class Shelf < ApplicationRecord
end
"##;

const DESK: &str = r##"class Desk < ApplicationRecord
end
"##;

const READER: &str = r##"class Reader < ApplicationRecord
end
"##;

const MARK: &str = r##"class Mark < ApplicationRecord
  belongs_to :markable, polymorphic: true
end
"##;

const PAPER: &str = r##"class Paper < ApplicationRecord
  belongs_to :shelf, touch: true, optional: false
  belongs_to :desk, optional: true
  belongs_to :reader, touch: true, optional: true
  has_many :marks, as: :markable, dependent: :destroy
end
"##;

const MAP_PAPER: &str = r##"class MapPaper < Paper
  belongs_to :shelf, optional: false
  belongs_to :desk, optional: false
  belongs_to :reader, optional: true
  has_many :marks, as: :markable, dependent: :destroy
end
"##;

const OLD_MAP_PAPER: &str = r##"class OldMapPaper < MapPaper
end
"##;

const NOTE_PAPER: &str = r##"class NotePaper < Paper
end
"##;

const SLIP: &str = r##"class Slip < ApplicationRecord
  belongs_to :shelf, optional: false
end
"##;

const LONG_SLIP: &str = r##"class LongSlip < Slip
  belongs_to :shelf, optional: false
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class PaperTest < ActiveSupport::TestCase
  def errors_of(paper)
    paper.valid?
    paper.errors.full_messages
  end

  test "each asks for its parent, once for each declaration" do
    assert_equal ["Shelf must exist"], errors_of(Paper.new)
    assert_equal ["Shelf must exist"], errors_of(NotePaper.new)
    assert_equal ["Shelf must exist"], errors_of(Slip.new)
    assert_equal ["Shelf must exist", "Shelf must exist"], errors_of(LongSlip.new)
  end

  test "beside a has_many, equal errors are one" do
    assert_equal ["Shelf must exist", "Desk must exist"], errors_of(MapPaper.new)
    assert_equal ["Shelf must exist", "Desk must exist"], errors_of(OldMapPaper.new)
  end

  test "the association is the parent's, and still touches" do
    shelf = Shelf.create!(name: "a")
    desk = Desk.create!(name: "d")
    map = MapPaper.create!(title: "Atlas", shelf: shelf, desk: desk)
    assert_equal ["a", "d", nil], [map.shelf.name, map.desk.name, map.reader]
    Shelf.update_all(updated_at: nil)
    map.update!(title: "Plan")
    assert_not_nil shelf.reload.updated_at
  end

  test "a has_many written again destroys its records once" do
    map = MapPaper.create!(title: "Atlas", shelf: Shelf.create!(name: "a"), desk: Desk.create!(name: "d"))
    Mark.create!(text: "x", markable: map)
    kept = Mark.create!(text: "y", markable: Paper.create!(title: "p", shelf: map.shelf))
    assert_equal ["x"], map.marks.map { |mark| mark.text }
    assert_equal "Paper", map.marks.first.markable_type
    map.destroy!
    assert_equal [kept.id], Mark.pluck(:id)
  end
end
"##;
