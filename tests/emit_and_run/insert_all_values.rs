//! The runtime's bulk inserts cast, scope and name columns as Rails does (#2460).

#[path = "../support/prerequisite.rs"]
mod prerequisite;

use super::insert_all_values_app as contract;
use std::path::Path;

#[test]
fn bulk_inserts_answer_as_rails_does() {
    let run = contract::app().run_ruby(contract::DRIVER);
    run.assert_passes();
    assert_eq!(run.stdout, contract::EXPECTED, "stderr:\n{}", run.stderr);
}

/// Not in the script Spinel runs too: its time parser raises on a month's name, and its integers end where the column's do.
/// The answers are Rails 8.1.4's.
#[test]
fn a_named_month_is_read_and_a_wide_integer_refused() {
    let run = contract::app().run_ruby(
        r##"day = Entry.insert_all!([{ day: "Jan 2 2026" }], returning: [:day]).rows
at = Entry.insert_all!([{ at: "Jan 2 2026 3pm" }], returning: [:at]).rows
raise [day, at].inspect unless day == [["2026-01-02"]] && at[0][0][0, 16] == "2026-01-02 15:00"
got = [2**63, -(2**63) - 1, "9223372036854775808", 2**63 - 1, -(2**63)].map do |qty|
  Entry.where(label: "wide").insert_all!([{ ratio: 1.0, status: 0, day: nil, qty: qty }])
  "written"
rescue ActiveModel::RangeError, ActiveRecord::CheckViolation => e
  e.class.name
end
raise got.inspect unless got == ["ActiveModel::RangeError"] * 3 + ["written", "ActiveRecord::CheckViolation"]
"##,
    );
    run.assert_passes();
}

#[test]
fn the_expected_values_are_rails_own() {
    let helper = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/rails_oracle.rb");
    let script = format!(
        r#"require {helper:?}
unless RailsOracle.available?("activerecord", sqlite3: ">= 2.9")
  warn "skipping insert_all_values oracle: #{{RailsOracle.label}} needs activerecord and sqlite3"
  exit 77
end
RailsOracle.activate("activerecord", sqlite3: ">= 2.9")
require "active_record"
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.verbose = false
{}{}{}{}{}{}{}"#,
        contract::SCHEMA, contract::ENTRY, contract::PARCEL, contract::SPECIAL, contract::CRATE, contract::SERVICE, contract::DRIVER,
    );
    let Some(out) = prerequisite::output_of(std::process::Command::new("ruby").args(["-e", &script])) else {
        return;
    };
    if out.status.code() == Some(77) {
        prerequisite::missing(String::from_utf8_lossy(&out.stderr).trim());
        return;
    }
    assert!(out.status.success(), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), contract::EXPECTED);
}
