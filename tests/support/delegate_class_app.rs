//! `class X < DelegateClass(Y)`, and a SimpleDelegator that sends on what it does not define. Run on Rails 8.1.4 too.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\n  create_table \"books\", force: :cascade do |t|\n    t.string \"title\"\n    t.integer \"pages\"\n  end\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/book.rb", "class Book < ApplicationRecord\n  def thick? = pages > 300\nend\n")
        .write("app/models/card.rb", CARD)
        .write("app/services/stamped_card.rb", STAMPED)
        .write("app/models/book_list.rb", LIST)
        .write("app/models/book_label.rb", LABEL)
        .write("app/services/desk/queue.rb", QUEUE)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("test/models/card_test.rb", TEST)
}

const CARD: &str = r##"class Card
  attr_accessor :name, :size

  def initialize(name, size)
    @name = name
    @size = size
  end

  def title(mark = ".") = "#{name}#{mark}"
  def to_row = [name, size]
end
"##;

const STAMPED: &str = r##"class StampedCard < DelegateClass(Card)
  alias row to_row
  alias card __getobj__

  def initialize(card, stamps)
    super(card)
    @stamps = stamps
  end

  def title(mark = "!") = super(mark).upcase
  def full? = @stamps.length >= size
  def told = "#{name}: #{card.size}"
end
"##;

const LIST: &str = r##"class BookList < DelegateClass(::Array)
  attr_accessor :token

  def initialize(books = [])
    super(books)
  end

  def next? = !token.nil?
  def titles = map(&:title)

  def self.of(books, token = nil)
    list = new(books)
    list.token = token
    list
  end
end
"##;

const QUEUE: &str = r##"module Desk
  class Queue
    attr_reader :names

    def initialize(names) = @names = names
    def add(name) = names.push(name)

    class Open < DelegateClass(Queue)
      def add(name)
        super(name.capitalize)
        self
      end
    end
  end
end
"##;

const LABEL: &str = r##"class BookLabel < SimpleDelegator
  def title = "<#{super}>"
  def told = "#{title} #{pages}"
end
"##;

const TEST: &str = r##"require "test_helper"

class CardTest < ActiveSupport::TestCase
  test "a class of the app's own" do
    card = StampedCard.new(Card.new("ann", 2), ["a"])
    assert_equal ["ANN!", "ANN?", "ann", 2], [card.title, card.title("?"), card.name, card.size]
    assert_equal [["ann", 2], "ann: 2", false], [card.row, card.told, card.full?]
    card.size = 1
    assert card.full?
    assert_equal 1, card.card.size
    card.__setobj__(Card.new("bob", 5))
    assert_equal "BOB!", card.title
  end

  test "an Array" do
    books = [Book.create!(title: "Dune", pages: 400), Book.create!(title: "Emma", pages: 200)]
    list = BookList.of(books, "t1")
    assert_equal [2, ["Dune", "Emma"], true], [list.size, list.titles, list.next?]
    assert_equal ["Dune"], list.select(&:thick?).map(&:title)
    list << Book.new(title: "Ubik", pages: 210)
    assert_equal ["Ubik", false], [list.last.title, BookList.new.next?]
    assert_equal 3, list.length
  end

  test "one within the class it wraps" do
    queue = Desk::Queue::Open.new(Desk::Queue.new(["Ann"]))
    assert_equal ["Ann", "Bob", "Cy"], queue.add("bob").add("cy").names
  end

  test "a SimpleDelegator" do
    label = BookLabel.new(Book.create!(title: "Dune", pages: 400))
    assert_equal ["<Dune>", "<Dune> 400", true], [label.title, label.told, label.thick?]
  end
end
"##;
