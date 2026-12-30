//! `regenerate_<token>`, a range of dates folded, and form objects with the parts of Active Model they do not call. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :cards, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/card.rb", CARD)
        .write("app/models/form_base.rb", "class FormBase\n  include ActiveModel::Model\n  include ActiveModel::Callbacks\n  include ActiveModel::Validations::Callbacks\n\n  attr_reader :steps\n  before_validation :count_step\n  after_validation { @steps << :checked }\n\n  def count_step\n    @steps = (@steps || []) << :counted\n  end\nend\n")
        .write("app/models/card_form.rb", "class CardForm < FormBase\n  attr_accessor :reader\n  validates :reader, presence: true\n  before_validation :tidy\n\n  def tidy\n    @steps << :tidied\n    self.reader = reader.to_s.strip\n  end\nend\n")
        .write("app/models/card_search.rb", SEARCH)
        .write("app/models/plain_base.rb", "class PlainBase\n  include ActiveModel::Model\n  include ActiveModel::Validations::Callbacks\nend\n")
        .write("app/models/pin_form.rb", "class PinForm < PlainBase\n  attr_accessor :pin\n  validates :pin, presence: true\n  before_validation :tidy\n\n  def tidy\n    throw :abort if pin == \"stop\"\n    self.pin = pin.to_s.strip\n  end\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/cards_controller.rb", "class CardsController < ApplicationController\n  def index\n    render plain: \"cards\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/card_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "cards" do |t|
    t.string "token"
    t.string "pin"
    t.string "reader"
    t.date "issued_on"
  end
end
"##;

const CARD: &str = r##"class Card < ApplicationRecord
  has_secure_token
  has_secure_token :pin, length: 30

  def renew
    regenerate_token && regenerate_pin
  end

  def self.given_out(from, to)
    days = (from..to).reduce(Hash.new(0)) { |counted, day| counted[day] = 0; counted }
    all.each { |card| days[card.issued_on] += 1 if days.key?(card.issued_on) }
    days.values
  end
end
"##;

const SEARCH: &str = r##"class CardSearch
  include ActiveModel::Model
  include ActiveModel::Serialization
  include ActiveModel::Attributes

  attribute :reader, :string
  attribute :limit, :integer

  validates :reader, presence: true

  def cards
    Card.where(reader: reader).limit(limit).to_a
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class CardTest < ActiveSupport::TestCase
  test "a token is made again, and saved" do
    card = Card.create!(reader: "ann")
    token = card.token
    pin = card.pin
    assert_equal true, card.regenerate_token
    assert_not_equal token, card.token
    assert_equal card.token, Card.find(card.id).token
    assert_equal pin, Card.find(card.id).pin
    assert card.renew
    assert_not_equal pin, card.pin
    assert_equal 30, Card.find(card.id).pin.length
  end

  test "a form object is validated, and a search reads its attributes" do
    form = CardForm.new(reader: " ann ")
    assert form.valid?
    assert_equal "ann", form.reader
    assert_equal [:counted, :tidied, :checked], form.steps
    assert_not CardForm.new(reader: " ").valid?
    pin = PinForm.new(pin: " 1 ")
    assert pin.valid?
    assert_equal "1", pin.pin
    assert_not PinForm.new(pin: " ").valid?
    assert_not PinForm.new(pin: "stop").valid?
    search = CardSearch.new(reader: "ann", limit: "2")
    assert_equal 2, search.limit
    3.times { Card.create!(reader: "ann") }
    assert_equal 2, search.cards.size
    assert_not CardSearch.new(limit: 1).valid?
  end

  test "a range of days is folded" do
    day = Date.new(2026, 5, 30)
    Card.create!(reader: "ann", issued_on: day)
    Card.create!(reader: "bob", issued_on: day + 2)
    Card.create!(reader: "cat", issued_on: day + 9)
    assert_equal [1, 0, 1, 0], Card.given_out(day, day + 3)
  end
end
"##;
