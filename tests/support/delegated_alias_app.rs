//! An `alias` of a method a superclass makes with `delegate`, as forem's policies write, and a
//! delegated method called with arguments outside the class that declares it. Run on Rails 8.1.4 too.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/services/reader.rb", READER)
        .write("app/policies/base_policy.rb", BASE)
        .write("app/policies/loan_policy.rb", LOAN)
        .write("app/services/desk.rb", DESK)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("test/models/loan_policy_test.rb", TEST)
}

const READER: &str = r##"class Reader
  attr_reader :name

  def initialize(name) = @name = name

  def keeper? = name == "Ann"
  def late? = name == "Bob"
  def fine(days = 1, rate: 2) = days * rate
  def owes(days) = days * 10
  def titles = yield(name)
end
"##;

const BASE: &str = r##"class BasePolicy
  attr_reader :reader

  delegate :keeper?, to: :reader, prefix: true
  delegate :name, to: :reader, prefix: :their
  delegate :late?, to: :reader
  delegate :fine, :owes, :titles, to: :reader

  def initialize(reader)
    @reader = reader
  end
end
"##;

const LOAN: &str = r##"class LoanPolicy < BasePolicy
  alias edit? reader_keeper?
  alias title their_name
  alias blocked? late?
  alias charge owes

  def week = charge(7)
  def month = fine(30)
end
"##;

// Calls the forwarders from outside their class: with arguments and without, with keywords, and with a block.
const DESK: &str = r##"class Desk
  def bill(name)
    policy = BasePolicy.new(Reader.new(name))
    [policy.fine, policy.fine(3), policy.fine(3, rate: 5), policy.owes(2), policy.titles { |title| title.size }]
  end
end
"##;

const TEST: &str = r##"require "test_helper"

class LoanPolicyTest < ActiveSupport::TestCase
  test "each alias answers what the delegated method does" do
    ann = LoanPolicy.new(Reader.new("Ann"))
    bob = LoanPolicy.new(Reader.new("Bob"))
    assert_equal [true, "Ann", false], [ann.edit?, ann.title, ann.blocked?]
    assert_equal [false, "Bob", true], [bob.edit?, bob.title, bob.blocked?]
  end

  test "a delegated method takes what the app passes it" do
    assert_equal [2, 6, 15, 20, 3], Desk.new.bill("Ann")
    ann = LoanPolicy.new(Reader.new("Ann"))
    assert_equal [70, 60], [ann.week, ann.month]
  end
end
"##;
