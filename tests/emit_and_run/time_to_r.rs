//! `Time#to_r` answers CRuby's exact `Rational` epoch seconds on the Ruby family,
//! rejects invalid receivers and arities during analysis, and refuses strict targets
//! (which carry no `Rational` runtime) unless a `Time` subclass defines its own
//! instance `#to_r` or the call is class-side.

use super::emit_and_run;
use roundhouse::project::BuildTarget;

fn base_app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
        )
        .write(
            "db/schema.rb",
            r##"ActiveRecord::Schema.define do
  create_table "posts", force: :cascade do |t|
    t.datetime "published_at"
  end
end
"##,
        )
}

fn positive_app() -> emit_and_run::Overlay {
    base_app()
        .write("app/models/custom_time.rb", "class CustomTime < Time\nend\n")
        .write(
            "app/models/custom_return_time.rb",
            "class CustomReturnTime < Time\n  def to_r = \"custom\"\nend\n",
        )
        .write(
            "app/models/post.rb",
            r##"class Post < ApplicationRecord
  def exact_published_at
    published_at&.to_r
  end

  def direct_published_at_to_r
    published_at.to_r
  end

  def self.check(label, ok)
    raise "#{label} failed" unless ok
  end

  def self.utc_exact
    t = Time.utc(2026, 1, 2, 3, 4, 5, 123456)
    r = t.to_r
    [r.is_a?(Rational), r.numerator, r.denominator, (r * 1_000_000).to_i, r.to_f == t.to_f]
  end

  def self.current_exact
    t = Time.current
    r = t.to_r
    [r.is_a?(Rational), r == t.tv_sec + Rational(t.tv_nsec, 1_000_000_000)]
  end

  def self.column_exact
    t = Time.utc(2026, 1, 2, 3, 4, 5, 123456)
    with_time = Post.find(Post.create!(published_at: t).id)
    without_time = Post.find(Post.create!(published_at: nil).id)
    stored = with_time.published_at
    return nil if stored.nil?

    direct = with_time.direct_published_at_to_r
    safe_present = with_time.exact_published_at
    safe_nil = without_time.exact_published_at
    expected = stored.tv_sec + Rational(stored.tv_nsec, 1_000_000_000)
    [
      direct.is_a?(Rational),
      direct == expected,
      safe_present.is_a?(Rational),
      safe_present == expected,
      safe_nil.nil?
    ]
  end

  def self.subclass_inherited
    r = CustomTime.utc(2026, 1, 2, 3, 4, 5, 123456).to_r
    [r.is_a?(Rational), r.numerator, r.denominator]
  end

  def self.subclass_override
    CustomReturnTime.utc(2026, 1, 2, 3, 4, 5, 123456).to_r
  end

  def self.symbol_to_proc
    mapped = [Time.utc(2026, 1, 2, 3, 4, 5, 123456)].map(&:to_r)
    r = mapped.first
    return nil if r.nil?

    [r.is_a?(Rational), r.numerator, r.denominator]
  end

  def self.dynamic_sends
    t = Time.utc(2026, 1, 2, 3, 4, 5, 123456)
    r1 = t.send(:to_r)
    r2 = t.public_send(:to_r)
    r3 = t.__send__(:to_r)
    [
      [r1.is_a?(Rational), r1.numerator, r1.denominator],
      [r2.is_a?(Rational), r2.numerator, r2.denominator],
      [r3.is_a?(Rational), r3.numerator, r3.denominator]
    ]
  end

  def self.run_probe
    check("utc_exact", utc_exact == [true, 27614422580054, 15625, 1767323045123456, true])
    check("current_exact", current_exact == [true, true])
    check("column_exact", column_exact == [true, true, true, true, true])
    check("subclass_inherited", subclass_inherited == [true, 27614422580054, 15625])
    check("subclass_override", subclass_override == "custom")
    check("symbol_to_proc", symbol_to_proc == [true, 27614422580054, 15625])
    check(
      "dynamic_sends",
      dynamic_sends == [
        [true, 27614422580054, 15625],
        [true, 27614422580054, 15625],
        [true, 27614422580054, 15625]
      ]
    )
  end
end
"##,
        )
}

const SCRIPT: &str = "Post.run_probe\nputs \"time_to_r passed\"\n";

#[test]
fn time_to_r_runs() {
    let run = positive_app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("time_to_r passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn time_to_r_runs_on_spinel() {
    let run = positive_app().run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("time_to_r passed"), "{}", run.stdout);
}

#[test]
fn time_to_r_rejects_invalid_arities_and_receivers() {
    for (label, probe) in [
        ("extra arg on Time", "Time.now.to_r(1)"),
        ("extra arg on Time subclass", "CustomTime.utc(2026, 1, 2, 3, 4, 5, 123456).to_r(1)"),
        ("Date#to_r", "Date.today.to_r"),
        ("class-side Time.to_r", "Time.to_r"),
        ("Time.zone.to_r", "Time.zone.to_r"),
    ] {
        let errors = base_app()
            .write("app/models/custom_time.rb", "class CustomTime < Time\nend\n")
            .write(
                "app/models/post.rb",
                &format!("class Post < ApplicationRecord\n  def self.go\n    {probe}\n  end\nend\n"),
            )
            .check_errors();
        assert!(
            !errors.is_empty() && errors.iter().any(|e| e.contains("to_r")),
            "{label}: expected error mentioning `to_r`, got {errors:#?}"
        );
    }
}

#[test]
fn time_to_r_is_reported_on_a_strict_target() {
    // Direct Time#to_r
    let (_, errors) = base_app()
        .write(
            "app/models/post.rb",
            "class Post < ApplicationRecord\n  def self.go\n    Time.utc(2026, 1, 2, 3, 4, 5, 123456).to_r\n  end\nend\n",
        )
        .emit(BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("Time#to_r")), "direct: {errors:#?}");

    // Nullable Time? column (published_at&.to_r)
    let (_, errors) = base_app()
        .write(
            "app/models/post.rb",
            "class Post < ApplicationRecord\n  def exact\n    published_at&.to_r\n  end\nend\n",
        )
        .emit(BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("Time#to_r")), "nullable: {errors:#?}");

    // Time subclass without its own instance `to_r`
    let (_, errors) = base_app()
        .write("app/models/custom_time.rb", "class CustomTime < Time\nend\n")
        .write(
            "app/models/post.rb",
            "class Post < ApplicationRecord\n  def self.go\n    CustomTime.utc(2026, 1, 2, 3, 4, 5, 123456).to_r\n  end\nend\n",
        )
        .emit(BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("Time#to_r")), "subclass without override: {errors:#?}");

    // Time subclass with ONLY a class-side `def self.to_r` still inherits instance `Time#to_r`
    let (_, errors) = base_app()
        .write(
            "app/models/class_only_time.rb",
            "class ClassOnlyTime < Time\n  def self.to_r = \"cls\"\nend\n",
        )
        .write(
            "app/models/post.rb",
            "class Post < ApplicationRecord\n  def self.go\n    ClassOnlyTime.utc(2026, 1, 2, 3, 4, 5, 123456).to_r\n  end\nend\n",
        )
        .emit(BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("Time#to_r")), "subclass class-side only: {errors:#?}");

    // Dynamic literal sends on Time
    for via in ["send", "public_send", "__send__"] {
        let (_, errors) = base_app()
            .write(
                "app/models/post.rb",
                &format!(
                    "class Post < ApplicationRecord\n  def self.go\n    Time.utc(2026, 1, 2, 3, 4, 5, 123456).{via}(:to_r)\n  end\nend\n"
                ),
            )
            .emit(BuildTarget::Rust);
        assert!(errors.iter().any(|e| e.contains("Time#to_r")), "{via}: {errors:#?}");
    }
}

#[test]
fn time_to_r_override_and_class_side_are_not_refused_as_time_to_r_on_a_strict_target() {
    // Time subclass defining its own instance `def to_r`
    let subclass_override = || {
        base_app()
            .write(
                "app/models/custom_return_time.rb",
                "class CustomReturnTime < Time\n  def to_r = \"custom\"\nend\n",
            )
            .write(
                "app/models/post.rb",
                "class Post < ApplicationRecord\n  def self.go\n    CustomReturnTime.utc(2026, 1, 2, 3, 4, 5, 123456).to_r\n  end\nend\n",
            )
    };
    let check_errors = subclass_override().check_errors();
    assert!(check_errors.is_empty(), "subclass override check: {check_errors:#?}");
    let (_, rust_errors) = subclass_override().emit(BuildTarget::Rust);
    assert!(!rust_errors.iter().any(|e| e.contains("Time#to_r")), "subclass override rust: {rust_errors:#?}");

    // Isolated class-side `class Time; def self.to_r = "cls"; end; Time.to_r` with no instance `to_r` calls
    let class_side = || {
        base_app()
            .write(
                "app/models/time_ext.rb",
                "class Time\n  def self.to_r = \"cls\"\nend\n",
            )
            .write(
                "app/models/post.rb",
                "class Post < ApplicationRecord\n  def self.go\n    Time.to_r\n  end\nend\n",
            )
    };
    let check_errors = class_side().check_errors();
    assert!(check_errors.is_empty(), "class-side Time.to_r check: {check_errors:#?}");
    let (_, rust_errors) = class_side().emit(BuildTarget::Rust);
    assert!(!rust_errors.iter().any(|e| e.contains("Time#to_r")), "class-side Time.to_r rust: {rust_errors:#?}");
}
