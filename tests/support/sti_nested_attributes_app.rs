//! `accepts_nested_attributes_for` in a subclass's body. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :papers, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/paper.rb", PAPER)
        .write("app/models/concerns/counted.rb", COUNTED)
        .write("app/models/note_paper.rb", NOTE)
        .write("app/models/map_paper.rb", MAP)
        .write("app/models/mark.rb", "class Mark < ApplicationRecord\n  belongs_to :paper\n  validates :text, presence: true\nend\n")
        .write("app/models/fold.rb", "class Fold < ApplicationRecord\n  belongs_to :paper\n  validates :side, length: { maximum: 6 }\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/papers_controller.rb", "class PapersController < ApplicationController\n  def index\n    render plain: \"papers\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/paper_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "papers" do |t|
    t.string "type"
    t.string "name"
  end

  create_table "marks" do |t|
    t.integer "paper_id"
    t.string "text"
  end

  create_table "folds" do |t|
    t.integer "paper_id"
    t.string "side"
  end
end
"##;

const PAPER: &str = r##"class Paper < ApplicationRecord
  include Counted
  after_save :tag_folds
  validates :name, presence: true

  def tag_folds
    Fold.where(paper_id: id, side: "back").update_all(side: "tagged")
  end
end
"##;

const COUNTED: &str = r##"module Counted
  extend ActiveSupport::Concern

  included do
    after_save :count_folds
  end

  attr_reader :counted

  def count_folds
    @counted = Fold.where(paper_id: id, side: "back").count
  end
end
"##;

const NOTE: &str = r##"class NotePaper < Paper
  has_many :marks, class_name: "Mark", foreign_key: "paper_id", dependent: :destroy, inverse_of: :paper
  accepts_nested_attributes_for :marks, allow_destroy: true

  # A list of texts under one key is a mark for each.
  def marks_attributes=(attributes)
    attributes.each do |_key, given|
      if given["text"].is_a?(Array)
        given["text"].each { |text| marks.build(text: text) unless text.blank? }
      else
        super
      end
    end
  end
end
"##;

const MAP: &str = r##"class MapPaper < Paper
  has_many :folds, class_name: "Fold", foreign_key: "paper_id", dependent: :destroy, inverse_of: :paper
  accepts_nested_attributes_for :folds, reject_if: :all_blank
  validates :name, length: { maximum: 8 }
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class PaperTest < ActiveSupport::TestCase
  test "records are built, and saved with their paper" do
    map = MapPaper.new(name: "coast", folds_attributes: [{ side: "left" }, { side: "" }, { side: "right" }])
    assert_equal 0, Fold.count
    assert map.save
    assert_equal ["left", "right"], Fold.order(:id).map(&:side)
    assert_equal [map.id, map.id], Fold.order(:id).map(&:paper_id)
  end

  test "the model's own callbacks find the records saved" do
    map = MapPaper.create!(name: "coast", folds_attributes: [{ side: "left" }, { side: "back" }])
    assert_equal 1, map.counted
    assert_equal ["left", "tagged"], Fold.order(:id).map(&:side)
  end

  test "one is changed by its id, and one of another paper is not found" do
    map = MapPaper.create!(name: "coast", folds_attributes: [{ side: "left" }])
    other = MapPaper.create!(name: "hills", folds_attributes: [{ side: "top" }])
    map.update!(folds_attributes: { "0" => { id: map.folds.first.id, side: "bottom" } })
    assert_equal ["bottom"], MapPaper.find(map.id).folds.map(&:side)
    error = assert_raises(ActiveRecord::RecordNotFound) do
      map.update!(folds_attributes: { "0" => { id: other.folds.first.id, side: "bottom" } })
    end
    assert_equal "Couldn't find Fold with ID=#{other.folds.first.id} for MapPaper with ID=#{map.id}", error.message
  end

  test "the class's own writer goes on to the one made for it" do
    note = NotePaper.new(name: "list")
    note.marks_attributes = { "0" => { "text" => ["a", "", "b"] } }
    note.save!
    assert_equal ["a", "b"], Mark.order(:id).map(&:text)
    first = Mark.order(:id).first
    note = NotePaper.find(note.id)
    note.update!(marks_attributes: { "0" => { "id" => first.id.to_s, "_destroy" => "1" } })
    assert_equal ["b"], Mark.order(:id).map(&:text)
  end

  test "one that is not valid keeps its paper from being saved" do
    note = NotePaper.new(name: "list")
    note.marks_attributes = { "0" => { "text" => "" } }
    assert_not note.save
    assert_equal ["Marks text can't be blank"], note.errors.full_messages
    assert_equal 0, Paper.count
  end

  test "errors are told in the order they are declared" do
    map = MapPaper.new(name: "coastlines", folds_attributes: [{ side: "leftmost" }])
    assert_not map.valid?
    assert_equal ["Folds side is too long (maximum is 6 characters)", "Name is too long (maximum is 8 characters)"], map.errors.full_messages
  end

  test "the papers above and beside it are as they were" do
    Paper.create!(name: "plain")
    MapPaper.create!(name: "coast")
    assert_equal ["plain", "coast"], Paper.order(:id).map(&:name)
    NotePaper.create!(name: "list").destroy
    assert_equal 2, Paper.count
  end
end
"##;
