//! `**`, `%`, `frac`, `truncate`, a digit count worked out and `to_fs` of a BigDecimal. Expected values: Ruby 4.0.9 with Active
//! Support 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans, only: :index\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"loans\" do |t|\n    t.string \"name\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", LOAN)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", "class LoansController < ApplicationController\n  def index\n    render plain: Loan.step(3)\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/loan_test.rb";

const LOAN: &str = r##"class Loan < ApplicationRecord
  def self.step(places)
    (BigDecimal(10)**-places).to_s("F")
  end

  def self.whole?(text)
    BigDecimal(text).frac == 0
  end

  def self.rounded(text, places)
    BigDecimal(text).round(places).to_f
  end

  def self.parts(text)
    number = BigDecimal(text)
    [number.frac, number.fix, number.truncate(1), number % 7, number.remainder(7), number.floor(1), number.ceil(1), number.floor(-2)].map { |part| part.to_s("F") }
  end

  def self.integers(text)
    number = BigDecimal(text)
    [number.truncate, number.floor, number.ceil, number.round, number.scale, number.precision]
  end

  def self.formatted(text)
    number = BigDecimal(text)
    [number.to_fs(:delimited), number.to_fs(:delimited, delimiter: "."), number.to_fs(:currency), number.to_fs(:rounded, precision: 1), number.to_fs(:percentage, precision: 0)]
  end

  def self.shared(amount, people)
    people > 0 ? BigDecimal(amount) / people : nil
  end

  def self.left(amount, people)
    share = shared(amount, people)
    return "none" if share.nil?
    (BigDecimal(amount) - share).to_s("F")
  end

  def self.shelves(text)
    full, over = BigDecimal(text).divmod(2)
    pair = BigDecimal(text).divmod(2)
    [full / 4, over.to_s("F"), pair.first / 4, pair[1].to_s("F")]
  end

  def self.checks(text)
    number = BigDecimal(text)
    [number.finite?, number.nan?, number.nonzero?.nil?]
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class LoanTest < ActiveSupport::TestCase
  test "the answers of Ruby and Active Support" do
    assert_equal "0.001", Loan.step(3)
    assert_equal "1.0", Loan.step(0)
    assert_equal [true, false], [Loan.whole?("3.0"), Loan.whole?("3.1")]
    assert_equal [12345.68, 12345.7, 12346.0, 12300.0], [2, 1, 0, -2].map { |places| Loan.rounded("12345.678", places) }
    assert_equal ["0.678", "12345.0", "12345.6", "4.678", "4.678", "12345.6", "12345.7", "12300.0"], Loan.parts("12345.678")
    assert_equal ["-0.678", "-12345.0", "-12345.6", "2.322", "-4.678", "-12345.7", "-12345.6", "-12400.0"], Loan.parts("-12345.678")
    assert_equal [-12345, -12346, -12345, -12346, 3, 8], Loan.integers("-12345.678")
    assert_equal ["1,234,567.891", "1.234.567.891", "$1,234,567.89", "1234567.9", "1234568%"], Loan.formatted("1234567.891")
    assert_equal ["-1,200.0", "-1.200.0", "-$1,200.00", "-1200.0", "-1200%"], Loan.formatted("-1200")
    assert_equal ["7.5", "none"], [Loan.left("10", 4), Loan.left("10", 0)]
    assert_equal [1, "1.5", 1, "1.5"], Loan.shelves("11.5")
    assert_equal [[true, false, true], [true, false, false]], [Loan.checks("0"), Loan.checks("1.5")]
  end
end
"##;
