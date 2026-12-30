//! Core methods CRuby and Spinel both answer: a week's day, sets of an Array, a Hash backwards and flat, a Time held in a
//! range, where a match stands, permitted parameters merged with an optional Hash, and a number written out. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", LOAN)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", "class LoansController < ApplicationController\n  def index\n    render plain: link(\"/loans\")\n  end\n\n  def link(path, extra = {})\n    kept = params.permit(:reader, shelf: []).to_h\n    kept[:all] = 1\n    kept.merge!(extra) if extra.present?\n    \"#{path}?#{kept.to_query}\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/loan_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "loans" do |t|
    t.string "reader"
    t.integer "fee"
    t.datetime "due_at"
    t.date "given_on"
  end
end
"##;

const LOAN: &str = r##"class Loan < ApplicationRecord
  def self.week(year, number)
    Date.commercial(year.to_i, number)
  end

  def self.readers_in(names)
    pluck(:reader).intersection(names)
  end

  def self.sorted_readers_in(names)
    order(:id).readers_in(names)
  end

  def self.last_first
    out = []
    order(:id).group_by(&:reader).reverse_each { |reader, loans| out << "#{reader}#{loans.size}" }
    out
  end

  def self.links(text)
    spans = []
    text.scan(%r{https?://[a-z./]+}) do
      from = Regexp.last_match.begin(0)
      to = Regexp.last_match.end(0)
      spans << text[from...to]
    end
    spans
  end

  def self.link?(text)
    URI::DEFAULT_PARSER.make_regexp(%w[http https]).match?(text)
  end

  def due_by(latest)
    due_at.clamp(..latest)
  end

  def charged
    [fee.to_f, 0].max.to_fs(:delimited)
  end

  def fee_text
    ActiveSupport::NumberHelper.number_to_delimited(fee, delimiter: " ")
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class LoanTest < ActionDispatch::IntegrationTest
  test "a week's day" do
    assert_equal Date.new(2026, 1, 26), Loan.week("2026", 5)
    assert_equal Date.new(2026, 1, 28), Date.commercial(2026, 5, 3)
    assert Date.valid_commercial?(2026, 53, 1)
    assert_not Date.valid_commercial?(2025, 53, 1)
  end

  test "sets of an array keep the first list's order" do
    ["cy", "ann", nil, "ann", "bob"].each { |name| Loan.create!(reader: name) }
    assert_equal ["ann", nil], Loan.sorted_readers_in([nil, "ann"])
    assert_equal ["cy", nil, "bob"], Loan.order(:id).pluck(:reader).difference(["ann"])
    assert_equal ["b", "a", "c"], ["b", "a", "b"].union(["c", "a"])
    assert_equal ["b"], ["b", "a", "b"].intersection(["b", "c"], ["b"])
  end

  test "a hash is walked backwards and flattened by its pairs" do
    ["ann", "bob", "ann"].each { |name| Loan.create!(reader: name) }
    assert_equal ["bob1", "ann2"], Loan.last_first
    pairs = []
    { "a" => 1, "b" => 2 }.reverse_each { |pair| pairs << pair.join(":") }
    assert_equal ["b:2", "a:1"], pairs
    assert_equal ["ann", ["x", ["y"]], "bob", []], { "ann" => ["x", ["y"]], "bob" => [] }.flatten
    assert_equal ["ann", ["x", ["y"]], "bob", []], { "ann" => ["x", ["y"]], "bob" => [] }.flatten(1)
    assert_equal ["ann", "x", ["y"], "bob"], { "ann" => ["x", ["y"]], "bob" => [] }.flatten(2)
  end

  test "a time and a date are held in a range" do
    early = Time.utc(2026, 5, 1)
    late = Time.utc(2026, 5, 9)
    loan = Loan.create!(due_at: late)
    assert_equal early, loan.due_by(early)
    assert_equal late, loan.due_by(late + 60)
    assert_equal early, (early - 60).clamp(early, late)
    assert_equal Date.new(2026, 5, 9), Date.new(2026, 6, 1).clamp(Date.new(2026, 5, 1), Date.new(2026, 5, 9))
    assert_equal Date.new(2026, 5, 1), Date.new(2026, 4, 1).clamp(Date.new(2026, 5, 1)..)
  end

  test "a match says where it stands" do
    assert_equal ["http://a.example/x", "https://b.example"], Loan.links("日 http://a.example/x and https://b.example !")
    assert_equal [], Loan.links("none")
    assert Loan.link?("at https://b.example")
    assert_not Loan.link?("ftp://b.example")
  end

  test "permitted parameters take an optional hash" do
    get loans_url(reader: "ann", shelf: ["a", "b"], other: 1)
    assert_equal "/loans?all=1&reader=ann&shelf%5B%5D=a&shelf%5B%5D=b", response.body
  end

  test "a number is written out" do
    assert_equal "12,345.0", Loan.new(fee: 12345).charged
    assert_equal "0", Loan.new(fee: -3).charged
    assert_equal "12 345", Loan.new(fee: 12345).fee_text
    assert_nil Loan.new.fee_text
  end
end
"##;
