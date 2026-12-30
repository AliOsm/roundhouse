//! Records a test makes through its owner's `has_many`. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :papers, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/mark.rb", "class Mark < ApplicationRecord\n  belongs_to :markable, polymorphic: true\nend\n")
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\n  belongs_to :paper\nend\n")
        .write("app/models/paper.rb", PAPER)
        .write("app/models/map_paper.rb", "class MapPaper < Paper\nend\n")
        .write("app/models/old_map_paper.rb", "class OldMapPaper < MapPaper\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/papers_controller.rb", "class PapersController < ApplicationController\n  def index\n    render plain: \"papers\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/paper_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "papers" do |t|
    t.string "type"
    t.string "title"
  end

  create_table "loans" do |t|
    t.string "reader"
    t.integer "paper_id"
  end

  create_table "marks" do |t|
    t.string "text"
    t.string "markable_type"
    t.integer "markable_id"
  end
end
"##;

const PAPER: &str = r##"class Paper < ApplicationRecord
  has_many :marks, as: :markable
  has_many :loans
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class PaperTest < ActiveSupport::TestCase
  def owner_of(mark)
    mark = Mark.find(mark.id)
    [mark.text, mark.markable_type, mark.markable_id]
  end

  test "a polymorphic child names its owner" do
    paper = Paper.create!(title: "p")
    mark = paper.marks.create!(text: "a")
    assert_equal ["a", "Paper", paper.id], owner_of(mark)
    built = paper.marks.build(text: "b")
    assert_equal ["Paper", paper.id], [built.markable_type, built.markable_id]
    assert_equal ["a"], Paper.find(paper.id).marks.map { |m| m.text }
  end

  test "the owner's type wins over one that is given" do
    paper = Paper.create!(title: "p")
    mark = paper.marks.create!(text: "a", markable_type: "Loan")
    assert_equal ["a", "Paper", paper.id], owner_of(mark)
  end

  test "a subclass names the class of the table" do
    map = OldMapPaper.create!(title: "m")
    mark = map.marks.create!(text: "c")
    assert_equal ["c", "Paper", map.id], owner_of(mark)
    assert_equal ["c"], OldMapPaper.find(map.id).marks.map { |m| m.text }
  end

  test "a subclass makes the children its parent declares" do
    map = MapPaper.create!(title: "m")
    loan = map.loans.create!(reader: "Ann")
    assert_equal map.id, Loan.find(loan.id).paper_id
    assert_equal map.id, map.loans.build(reader: "Bo").paper_id
    assert_equal ["Ann"], MapPaper.find(map.id).loans.map { |l| l.reader }
  end
end
"##;
