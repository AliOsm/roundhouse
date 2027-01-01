//! `validates :attr, comparison: { … }` (Rails' `ComparisonValidator`, activemodel 8.1): each option's bound is read
//! as it validates (a lambda of no parameters run on the class it was written in, maybe's `greater_than: -> {
//! min_supported_date }`, a class method; a Symbol the record's method; a literal), checked in Rails' option order, a nil or blank value is "can't be blank", and the message's `%{count}` is the bound
//! (`must be greater than 2020-01-01`); the last of a repeated option is checked, and an `ArgumentError` a check raises
//! is its error (`comparison of Integer with nil failed`). Ingest refused the validator ("comparison").

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

const COLUMNS: &str = "create_table \"articles\", force: :cascade do |t|\n    t.date \"published_on\"\n    t.integer \"rank\"\n    t.integer \"score\"";

const MODEL: &str = r#"class Article < ApplicationRecord
  has_many :comments, dependent: :destroy
  validates :published_on, comparison: { greater_than: -> { min_date } }, allow_nil: true
  validates :rank, comparison: { less_than_or_equal_to: 10, other_than: :banned_rank }, allow_nil: true
  validates :score, comparison: { greater_than: 10, greater_than: :no_floor }, allow_nil: true

  def no_floor
    nil
  end

  # A lambda of no parameters runs on the class (Rails' `resolve_value` calls it as it is): a class method.
  def self.min_date
    Date.new(2020, 1, 1)
  end

  def banned_rank
    7
  end
"#;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", COLUMNS)
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n", MODEL)
}

const SCRIPT: &str = r##"
valid = { title: "Compare", body: "A body long enough to validate." }
def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
check("after the lambda's date", Article.new(**valid, published_on: Date.new(2021, 5, 1)).valid?, true)
early = Article.new(**valid, published_on: Date.new(2019, 5, 1))
check("before it", early.valid?, false)
check("message", early.errors.to_a, ["Published on must be greater than 2020-01-01"])
check("within the literal", Article.new(**valid, rank: 3).valid?, true)
high = Article.new(**valid, rank: 11)
check("over it", high.valid?, false)
check("literal message", high.errors.to_a, ["Rank must be less than or equal to 10"])
banned = Article.new(**valid, rank: 7)
check("the symbol's value", banned.valid?, false)
check("symbol message", banned.errors.to_a, ["Rank must be other than 7"])
# The last of a repeated option is the one checked; an ArgumentError of a check is its error, as Rails rescues it.
scored = Article.new(**valid, score: 5)
check("repeated option, nil bound", scored.valid?, false)
check("rescued message", scored.errors.to_a, ["Score comparison of Integer with nil failed"])
puts "comparison passed"
"##;

#[test]
fn a_comparison_reads_its_bounds_on_the_record_on_ruby() {
    let run = app().run_ruby(&format!("Db.configure(\":memory:\")\nSchema.statements.each {{ |sql| Db.exec(sql) }}\n{SCRIPT}"));
    run.assert_passes();
    assert!(run.stdout.contains("comparison passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_comparison_reads_its_bounds_on_the_record_on_spinel() {
    let run = app().run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("comparison passed"), "{}", run.stdout);
}

const REST_BOUND_COLUMNS: &str = "create_table \"articles\", force: :cascade do |t|\n    t.integer \"num_const\"\n    t.integer \"num_rec\"\n    t.integer \"cmp_const\"\n    t.integer \"cmp_rec\"";

const REST_BOUND_MODEL: &str = r#"class Article < ApplicationRecord
  has_many :comments, dependent: :destroy
  validates :num_const, numericality: { greater_than: ->(*) { 5 } }, allow_nil: true
  validates :num_rec, numericality: { greater_than: ->(r, *) { r.lo } }, allow_nil: true
  validates :cmp_const, comparison: { greater_than: ->(*) { 5 } }, allow_nil: true
  validates :cmp_rec, comparison: { greater_than: ->(r, *) { r.lo } }, allow_nil: true

  def lo
    10
  end
"#;

fn rest_bound_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", REST_BOUND_COLUMNS)
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n",
            REST_BOUND_MODEL,
        )
}

#[test]
fn numericality_and_comparison_bounds_accept_unused_rest_params_on_ruby() {
    let warnings = rest_bound_app().ingest_warnings();
    assert!(
        !warnings.iter().any(|w| w.contains("numericality:") || w.contains("comparison:")),
        "{warnings:#?}"
    );
    let run = rest_bound_app().run_ruby(
        r##"
Db.configure(":memory:")
Schema.statements.each { |sql| Db.exec(sql) }
def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
base = { title: "Bounds", body: "A body long enough to validate." }

check("num ->(*) ok", Article.new(**base, num_const: 6).valid?, true)
check("num ->(*) bad", Article.new(**base, num_const: 5).valid?, false)
check("num ->(r, *) ok", Article.new(**base, num_rec: 11).valid?, true)
check("num ->(r, *) bad", Article.new(**base, num_rec: 10).valid?, false)

check("cmp ->(*) ok", Article.new(**base, cmp_const: 6).valid?, true)
check("cmp ->(*) bad", Article.new(**base, cmp_const: 5).valid?, false)
check("cmp ->(r, *) ok", Article.new(**base, cmp_rec: 11).valid?, true)
check("cmp ->(r, *) bad", Article.new(**base, cmp_rec: 10).valid?, false)
puts "rest bounds passed"
"##,
    );
    run.assert_passes();
    assert!(run.stdout.contains("rest bounds passed"), "{}", run.stdout);
}

#[test]
fn numericality_and_comparison_rest_bounds_reading_implicit_self_stay_gaps() {
    let overlay = emit_and_run::real_blog()
        .edit(
            "db/schema.rb",
            "create_table \"articles\", force: :cascade do |t|",
            "create_table \"articles\", force: :cascade do |t|\n    t.integer \"num_gap\"\n    t.integer \"cmp_gap\"\n    t.integer \"ivar_gap\"",
        )
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n",
            "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n  def self.lo = 10\n  def self.floor = 5\n  validates :num_gap, numericality: { greater_than: ->(*) { lo } }, allow_nil: true\n  validates :cmp_gap, comparison: { greater_than: ->(*) { lo } }, allow_nil: true\n  validates :ivar_gap, numericality: { greater_than: -> { @floor ||= floor } }, allow_nil: true\n",
        );
    let diags = overlay.ingest_diagnostics();
    let errors: Vec<&str> = diags
        .iter()
        .filter(|d| d.severity == roundhouse::diagnostic::Severity::Error)
        .map(|d| d.message.as_str())
        .collect();
    assert!(errors.is_empty(), "unexpected ingest/parse error: {errors:#?}");
    let warnings: Vec<&str> = diags
        .iter()
        .filter(|d| d.severity == roundhouse::diagnostic::Severity::Warning)
        .map(|d| d.message.as_str())
        .collect();
    assert!(warnings.iter().any(|w| w.contains("validates :num_gap") && w.contains("numericality: greater_than")), "{warnings:#?}");
    assert!(warnings.iter().any(|w| w.contains("validates :cmp_gap") && w.contains("comparison: greater_than")), "{warnings:#?}");
    assert!(warnings.iter().any(|w| w.contains("validates :ivar_gap") && w.contains("numericality: greater_than")), "{warnings:#?}");
}

#[test]
fn comparison_class_side_lambda_with_retry_in_rescue_still_lowers_on_ruby() {
    let overlay = || {
        emit_and_run::real_blog()
            .edit(
                "db/schema.rb",
                "create_table \"articles\", force: :cascade do |t|",
                "create_table \"articles\", force: :cascade do |t|\n    t.integer \"retry_cmp\"",
            )
            .edit(
                "app/models/article.rb",
                "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n",
                "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n  def self.floor = 5\n  validates :retry_cmp, comparison: { greater_than: -> { begin; floor; rescue; retry; end } }, allow_nil: true\n",
            )
    };
    let warnings = overlay().ingest_warnings();
    assert!(!warnings.iter().any(|w| w.contains("comparison:")), "{warnings:#?}");
    let run = overlay().run_ruby(
        r##"
Db.configure(":memory:")
Schema.statements.each { |sql| Db.exec(sql) }
def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
base = { title: "Retry", body: "A body long enough to validate." }
check("above class floor", Article.new(**base, retry_cmp: 6).valid?, true)
check("at class floor", Article.new(**base, retry_cmp: 5).valid?, false)
puts "retry comparison passed"
"##,
    );
    run.assert_passes();
    assert!(run.stdout.contains("retry comparison passed"), "{}", run.stdout);
}
