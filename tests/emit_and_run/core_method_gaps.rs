use super::core_method_gaps_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn core_methods_answer_as_ruby() {
    app().run_test(TEST).assert_passes();
}

/// No strict runtime carries them. Each alone: a table with a date column is refused before any call is read.
#[test]
fn strict_targets_report_them() {
    let schema = "ActiveRecord::Schema.define(version: 1) do\n  create_table \"loans\" do |t|\n    t.string \"reader\"\n  end\nend\n";
    for (name, body) in [
        ("Array#intersection", "pluck(:reader).intersection([\"a\"])"),
        ("Array#difference", "pluck(:reader).difference([\"a\"])"),
        ("Array#union", "pluck(:reader).union([\"a\"])"),
        (
            "Hash#reverse_each",
            "{ \"a\" => 1 }.reverse_each { |name, count| puts \"#{name}#{count}\" }",
        ),
        ("Hash#flatten", "{ \"a\" => 1 }.flatten"),
        (
            "URI::RFC2396_Parser#make_regexp",
            "URI::DEFAULT_PARSER.make_regexp(%w[http])",
        ),
        ("MatchData#begin and #end", "Regexp.last_match.begin(0)"),
        (
            "Comparable#clamp on a Time or a Date",
            "Time.current.clamp(..Time.current)",
        ),
        ("Array#union", "([\"a\"] if count > 1)&.union([\"b\"])"),
        ("Hash#flatten", "({ \"a\" => 1 } if count > 1)&.flatten"),
        (
            "Comparable#clamp on a Time or a Date",
            "(Time.current if count > 1)&.clamp(..Time.current)",
        ),
        (
            "ActiveSupport::NumberHelper.number_to_delimited",
            "ActiveSupport::NumberHelper.number_to_delimited(1000)",
        ),
    ] {
        let model =
            format!("class Loan < ApplicationRecord\n  def self.asked\n    {body}\n  end\nend\n");
        let (_emitted, errors) = app()
            .write("db/schema.rb", schema)
            .write("app/models/loan.rb", &model)
            .write(TEST, "")
            .emit(BuildTarget::Rust);
        assert!(
            errors.iter().any(|e| e.contains(name)),
            "{name}: {errors:#?}"
        );
    }
}

/// `clamp` raises for a range that leaves its end out, and for a bound of another kind.
#[test]
fn a_clamp_ruby_refuses_is_reported() {
    for bound in ["...latest", "1, 2"] {
        let model = format!(
            "class Loan < ApplicationRecord\n  def due_by(latest = Time.current)\n    due_at.clamp({bound})\n  end\nend\n"
        );
        let (_emitted, errors) = app()
            .write("app/models/loan.rb", &model)
            .write(TEST, "")
            .emit(BuildTarget::Ruby);
        assert!(
            errors.iter().any(|e| e.contains("clamp")),
            "{bound}: {errors:?}"
        );
    }
}

/// An app's own `Date` is not Ruby's.
#[test]
fn a_date_of_the_app_s_own_is_not_refused() {
    let model = "class Loan < ApplicationRecord\n  def self.asked\n    Billing::Date.commercial(2026, 5)\n  end\nend\n";
    let own = "module Billing\n  class Date\n    def self.commercial(year, week) = \"#{year}-#{week}\"\n  end\nend\n";
    let schema = "ActiveRecord::Schema.define(version: 1) do\n  create_table \"loans\" do |t|\n    t.string \"reader\"\n  end\nend\n";
    let (_emitted, errors) = app()
        .write("db/schema.rb", schema)
        .write("app/models/loan.rb", model)
        .write("app/models/billing/date.rb", own)
        .write(TEST, "")
        .emit(BuildTarget::Rust);
    assert!(
        !errors.iter().any(|e| e.contains("Date.commercial")),
        "{errors:#?}"
    );
}
