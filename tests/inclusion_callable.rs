//! `inclusion:` / `exclusion:` with a callable `in:`. Rails' `Clusivity`
//! calls a lambda or proc with the record and calls a Symbol on it
//! (activerecord 8.1.4):
//! - `in: ->(a) { a.class::CATEGORIES }` reads the record's own class, so
//!   a subclass's constant applies to its records;
//! - `in: -> { TONES }` runs its body with the record as `self`;
//! - `in: :allowed_moods` calls that method of the record;
//! - a set that is nil raises `NoMethodError` (`include?` on nil);
//! - the messages are "is not included in the list" and "is reserved".
//!
//! Ingest refused all of them ("inclusion: in"); the rule now carries the
//! set and the record answers it when it validates.

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

const COLUMNS: &str = "create_table \"articles\", force: :cascade do |t|\n    t.string \"type\"\n    t.string \"category\"\n    t.string \"tone\"\n    t.string \"mood\"\n    t.string \"word\"\n    t.string \"code\"\n    t.string \"region\"";

const MODEL: &str = r#"class Article < ApplicationRecord
  has_many :comments, dependent: :destroy
  CATEGORIES = %w(news opinion).freeze
  TONES = %w(calm loud).freeze

  validates :category, inclusion: { in: ->(a) { a.class::CATEGORIES } }
  validates :tone, inclusion: { in: -> { TONES } }
  validates :mood, inclusion: { in: :allowed_moods }
  validates :word, exclusion: { in: ->(record) { record.reserved_words } }
  validates :code, inclusion: { in: ->(a) { a.no_codes } }, if: -> { code == "check" }
  validates :region, inclusion: { in: ->(*) { %w(us eu) } }, allow_nil: true

  def allowed_moods
    %w(happy)
  end

  def reserved_words
    %w(admin root)
  end

  def no_codes
    nil
  end
"#;

const FEATURE: &str = "class Feature < Article\n  CATEGORIES = %w(spotlight).freeze\nend\n";

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", COLUMNS)
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n",
            MODEL,
        )
        .write("app/models/feature.rb", FEATURE)
}

const TEST: &str = r#"require "test_helper"

class ArticleInclusionCallableTest < ActiveSupport::TestCase
  VALID = { title: "Callable", body: "A body long enough to validate.", category: "news", tone: "calm", mood: "happy", word: "hello" }.freeze

  def article(**attrs)
    Article.new(**VALID, **attrs)
  end

  test "a lambda given the record reads the record's class" do
    assert article(category: "news").valid?
    record = article(category: "spotlight")
    assert_not record.valid?
    assert_equal ["Category is not included in the list"], record.errors.full_messages
  end

  test "a subclass's constant applies to its records" do
    assert Feature.new(**VALID, category: "spotlight").valid?
    assert_not Feature.new(**VALID, category: "news").valid?
  end

  test "a lambda without a parameter runs on the record" do
    assert article(tone: "calm").valid?
    assert_not article(tone: "quiet").valid?
  end

  test "a symbol calls the record's method" do
    assert article(mood: "happy").valid?
    assert_not article(mood: "sad").valid?
  end

  test "exclusion asks the callable too" do
    assert article(word: "hello").valid?
    record = article(word: "admin")
    assert_not record.valid?
    assert_equal ["Word is reserved"], record.errors.full_messages
  end

  test "a nil set raises as Rails does" do
    assert_raises(NoMethodError) { article(code: "check").valid? }
  end

  test "an unused rest parameter lambda lowers cleanly" do
    assert article(region: "us").valid?
    assert_not article(region: "jp").valid?
  end
end
"#;

#[test]
fn a_callable_in_is_asked_on_the_record_on_ruby() {
    app().write("test/models/article_inclusion_callable_test.rb", TEST).run_test("test/models/article_inclusion_callable_test.rb").assert_passes();
}

const SPINEL_SCRIPT: &str = r##"
valid = { title: "Callable", body: "A body long enough to validate.", category: "news", tone: "calm", mood: "happy", word: "hello" }
def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
check("record's class", Article.new(**valid).valid?, true)
check("not in the record's class", Article.new(**valid, category: "spotlight").valid?, false)
check("subclass", Feature.new(**valid, category: "spotlight").valid?, true)
check("subclass rejects", Feature.new(**valid, category: "news").valid?, false)
check("arity 0", Article.new(**valid, tone: "quiet").valid?, false)
check("symbol", Article.new(**valid, mood: "sad").valid?, false)
reserved = Article.new(**valid, word: "admin")
check("exclusion", reserved.valid?, false)
check("exclusion message", reserved.errors.to_a, ["Word is reserved"])
raised = begin
  Article.new(**valid, code: "check").valid?
  "no error"
rescue NoMethodError
  "NoMethodError"
end
check("nil set", raised, "NoMethodError")
check("unused rest accepts", Article.new(**valid, region: "us").valid?, true)
check("unused rest rejects", Article.new(**valid, region: "jp").valid?, false)
puts "callable in: passed"
"##;

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_callable_in_is_asked_on_the_record_on_spinel() {
    let run = app().run_spinel_with_db(SPINEL_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("callable in: passed"), "{}", run.stdout);
}

/// A strict target has no class object to ask, so a callable that reads
/// `record.class::X` is refused where it is written, though the
/// validation is lowered after the analysis that refuses it elsewhere.
#[test]
fn a_strict_target_refuses_a_class_value_read_in_the_set() {
    let (_emitted, errors) = app().emit(roundhouse::project::BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("Module protocol") && e.contains("const_get")), "{errors:#?}");
}

// Rails 8.1.4 (oracle `inclusion_callable_cr.rb`): a set check asks the
// set for each element of an Array value (`value.all?`), so an exclusion
// rejects it only when every element is reserved and `[]` is in every set;
// a nil value is asked of the set as it is. A nested block that names the
// lambda's parameter rebinds it.
const ARRAY_COLUMNS: &str = "create_table \"articles\", force: :cascade do |t|\n    t.string \"shade\"\n    t.string \"tags\", array: true\n    t.string \"marks\", array: true";

const ARRAY_MODEL: &str = r#"class Article < ApplicationRecord
  has_many :comments, dependent: :destroy
  validates :shade, inclusion: { in: ->(record) { %w(red).map { |record| record } } }, allow_nil: true
  validates :tags, inclusion: { in: %w(a b) }
  validates :marks, exclusion: { in: ->(r) { %w(x) } }
"#;

fn array_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", ARRAY_COLUMNS)
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n",
            ARRAY_MODEL,
        )
}

const ARRAY_TEST: &str = r#"require "test_helper"

class ArticleArrayClusivityTest < ActiveSupport::TestCase
  def article(**attrs)
    Article.new(title: "Arrays", body: "A body long enough to validate.", tags: %w(a), **attrs)
  end

  test "a nested block's own parameter is not the record" do
    assert article(shade: "red").valid?
    assert_not article(shade: "blue").valid?
  end

  test "an Array value is included when every element is" do
    assert article(tags: %w(a b)).valid?
    assert article(tags: []).valid?
    record = article(tags: %w(a c))
    assert_not record.valid?
    assert_equal ["Tags is not included in the list"], record.errors.full_messages
    assert_not article(tags: nil).valid?
  end

  test "an Array value is reserved only when every element is" do
    assert article(marks: %w(x y)).valid?
    assert article(marks: nil).valid?
    assert_not article(marks: %w(x)).valid?
    assert_not article(marks: []).valid?
  end
end
"#;

#[test]
fn an_array_value_is_checked_element_by_element_on_ruby() {
    array_app().write("test/models/article_array_clusivity_test.rb", ARRAY_TEST).run_test("test/models/article_array_clusivity_test.rb").assert_passes();
}

/// A one-parameter callable's body keeps the class body's `self` in Rails
/// (`value.call(record)`), so a receiverless call in it runs on the class.
/// Lowered into the record's validation it would run on the record, so it
/// stays a gap.
#[test]
fn a_one_parameter_callable_calling_its_class_stays_a_gap() {
    let warnings = emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", "create_table \"articles\", force: :cascade do |t|\n    t.string \"mood\"")
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n",
            "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n  def self.allowed_moods = %w(happy)\n  validates :mood, inclusion: { in: ->(r) { allowed_moods } }\n",
        )
        .ingest_warnings();
    assert!(warnings.iter().any(|w| w.contains("inclusion: in")), "{warnings:#?}");
}

const ARRAY_SPINEL_SCRIPT: &str = r##"
def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
def article(shade: nil, tags: ["a"], marks: nil)
  Article.new(title: "Arrays", body: "A body long enough to validate.", shade: shade, tags: tags, marks: marks)
end
check("nested block parameter", article(shade: "red").valid?, true)
check("nested block parameter rejects", article(shade: "blue").valid?, false)
check("all included", article(tags: ["a", "b"]).valid?, true)
check("empty included", article(tags: []).valid?, true)
check("one not included", article(tags: ["a", "c"]).valid?, false)
check("nil not included", article(tags: nil).valid?, false)
check("not all reserved", article(marks: ["x", "y"]).valid?, true)
check("all reserved", article(marks: ["x"]).valid?, false)
check("empty reserved", article(marks: []).valid?, false)
puts "array clusivity passed"
"##;

#[test]
#[ignore = "requires the Spinel toolchain"]
fn an_array_value_is_checked_element_by_element_on_spinel() {
    let run = array_app().run_spinel_with_db(ARRAY_SPINEL_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("array clusivity passed"), "{}", run.stdout);
}

// Rails 8.1.4 (oracle `inclusion_numbered.rb`): `-> { _1.allowed }` has
// arity 1 and `-> { it.tones }` names the same parameter, so both are
// called with the record; `-> { [_1, _2] }` takes two and Rails raises
// ArgumentError.
const NUMBERED_MODEL: &str = r#"class Article < ApplicationRecord
  has_many :comments, dependent: :destroy
  validates :mood, inclusion: { in: -> { _1.allowed } }, allow_nil: true
  validates :tone, inclusion: { in: -> { it.tones } }, allow_nil: true

  def allowed
    %w(happy)
  end

  def tones
    %w(calm)
  end
"#;

const NUMBERED_SCRIPT: &str = r##"
def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
base = { title: "Numbered", body: "A body long enough to validate." }
check("_1 is the record", Article.new(**base, mood: "happy").valid?, true)
check("_1 rejects", Article.new(**base, mood: "sad").valid?, false)
check("it is the record", Article.new(**base, tone: "calm").valid?, true)
check("it rejects", Article.new(**base, tone: "loud").valid?, false)
puts "numbered parameters passed"
"##;

#[test]
fn a_numbered_or_it_parameter_is_the_record_on_ruby() {
    let run = emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", "create_table \"articles\", force: :cascade do |t|\n    t.string \"mood\"\n    t.string \"tone\"")
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n", NUMBERED_MODEL)
        .run_ruby(NUMBERED_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("numbered parameters passed"), "{}", run.stdout);
}

/// Two numbered parameters: Rails raises ArgumentError calling it with
/// the record, so it stays a gap.
#[test]
fn two_numbered_parameters_stay_a_gap() {
    let warnings = emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", "create_table \"articles\", force: :cascade do |t|\n    t.string \"word\"")
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n",
            "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n  validates :word, inclusion: { in: -> { [_1, _2] } }\n",
        )
        .ingest_warnings();
    assert!(warnings.iter().any(|w| w.contains("inclusion: in")), "{warnings:#?}");
}

// A set computed from constants (maybe's `in: DATE_FORMATS.map(&:last)`): Rails evaluates the expression once as the
// class loads and asks it `include?`; with no read of self, evaluating it as the record validates is the same set.
const COMPUTED_COLUMNS: &str = "create_table \"articles\", force: :cascade do |t|\n    t.string \"fmt\"\n    t.string \"sep\"";

const COMPUTED_MODEL: &str = r#"class Article < ApplicationRecord
  has_many :comments, dependent: :destroy
  FORMATS = [["US", "%m/%d"], ["EU", "%d.%m"]].freeze
  SEPARATORS = { comma: ",", semicolon: ";" }.freeze
  validates :fmt, inclusion: { in: FORMATS.map(&:last) }
  validates :sep, inclusion: { in: SEPARATORS.values.map { |s| s } }, allow_nil: true
"#;

fn computed_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", COMPUTED_COLUMNS)
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n", COMPUTED_MODEL)
}

const COMPUTED_SCRIPT: &str = r##"
valid = { title: "Computed", body: "A body long enough to validate.", fmt: "%d.%m" }
def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
check("in the computed set", Article.new(**valid).valid?, true)
bad = Article.new(**valid, fmt: "US")
check("not in it", bad.valid?, false)
check("message", bad.errors.to_a, ["Fmt is not included in the list"])
check("block-computed", Article.new(**valid, sep: ";").valid?, true)
check("block-computed rejects", Article.new(**valid, sep: "|").valid?, false)
puts "computed in: passed"
"##;

#[test]
fn a_set_computed_from_constants_is_asked_on_ruby() {
    let run = computed_app().run_ruby(&format!("Db.configure(\":memory:\")\nSchema.statements.each {{ |sql| Db.exec(sql) }}\n{COMPUTED_SCRIPT}"));
    run.assert_passes();
    assert!(run.stdout.contains("computed in: passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_set_computed_from_constants_is_asked_on_spinel() {
    let run = computed_app().run_spinel_with_db(COMPUTED_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("computed in: passed"), "{}", run.stdout);
}

// Unused rest parameters (`->(*)`, `->(*_)`, `->(r, *)`, `lambda { |*| … }`,
// `proc { |*_| … }`, `Proc.new { |*_| … }`): Rails' `Clusivity` calls them
// with the record (arity < 0, keeping class-body `self`), so they lower when
// the rest parameter is unused, there are no post-rest parameters, and the
// body neither reads implicit `self` nor contains unmovable ivars/jumps.
const LOCALE_PREF_MODEL: &str = r#"class LocalePreference
  include ActiveModel::API
  attr_accessor :locale

  validates :locale, inclusion: { in: ->(*) { I18n.available_locales.map(&:to_s) } }, allow_blank: true
end
"#;

fn locale_rest_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("config/locales/en.yml", "en:\n  hello: \"Hello\"\n")
        .write("config/locales/pl.yml", "pl:\n  hello: \"Czesc\"\n")
        .edit(
            "config/application.rb",
            "    # config.time_zone",
            "    config.i18n.available_locales = %i[en pl]\n    config.i18n.default_locale = :en\n    # config.time_zone",
        )
        .edit(
            "db/schema.rb",
            "create_table \"articles\", force: :cascade do |t|",
            "create_table \"articles\", force: :cascade do |t|\n    t.string \"locale\"",
        )
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n",
            "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n  validates :locale, inclusion: { in: ->(*) { I18n.available_locales.map(&:to_s) } }, allow_blank: true\n",
        )
        .write("app/models/locale_preference.rb", LOCALE_PREF_MODEL)
}

#[test]
fn unused_rest_param_with_available_locales_validates_active_model_and_active_record() {
    let warnings = locale_rest_app().ingest_warnings();
    assert!(
        !warnings.iter().any(|w| w.contains("inclusion: in") || w.contains("validates :locale")),
        "{warnings:#?}"
    );
    let run = locale_rest_app().run_ruby(
        r##"
Db.configure(":memory:")
Schema.statements.each { |sql| Db.exec(sql) }
def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
base = { title: "Locale", body: "A body long enough to validate." }

check("AR valid en", Article.new(**base, locale: "en").valid?, true)
check("AR valid pl", Article.new(**base, locale: "pl").valid?, true)
ar_bad = Article.new(**base, locale: "fr")
check("AR invalid", ar_bad.valid?, false)
check("AR message", ar_bad.errors.full_messages, ["Locale is not included in the list"])
check("AR blank empty", Article.new(**base, locale: "").valid?, true)
check("AR blank spaces", Article.new(**base, locale: "   ").valid?, true)
check("AR blank nil", Article.new(**base, locale: nil).valid?, true)

check("AM valid en", LocalePreference.new(locale: "en").valid?, true)
check("AM valid pl", LocalePreference.new(locale: "pl").valid?, true)
am_bad = LocalePreference.new(locale: "fr")
check("AM invalid", am_bad.valid?, false)
check("AM message", am_bad.errors.full_messages, ["Locale is not included in the list"])
check("AM blank empty", LocalePreference.new(locale: "").valid?, true)
check("AM blank spaces", LocalePreference.new(locale: "   ").valid?, true)
check("AM blank nil", LocalePreference.new(locale: nil).valid?, true)
puts "locale rest passed"
"##,
    );
    run.assert_passes();
    assert!(run.stdout.contains("locale rest passed"), "{}", run.stdout);
}

const REST_SHAPES_COLUMNS: &str = "create_table \"articles\", force: :cascade do |t|\n    t.string \"named_rest\"\n    t.string \"excluded_word\"\n    t.string \"record_rest\"\n    t.string \"lam_rest\"\n    t.string \"proc_rest\"\n    t.string \"proc_new_rest\"\n    t.string \"shadowed_rest\"\n    t.string \"paren_rest\"\n    t.string \"paren_numbered\"";

const REST_SHAPES_MODEL: &str = r#"class Article < ApplicationRecord
  has_many :comments, dependent: :destroy
  validates :named_rest, inclusion: { in: ->(*_) { %w[a b] } }, allow_nil: true
  validates :excluded_word, exclusion: { in: ->(*) { %w[admin root] } }, allow_nil: true
  validates :record_rest, inclusion: { in: ->(r, *) { r.allowed_moods } }, allow_nil: true
  validates :lam_rest, inclusion: { in: lambda { |*| %w[x y] } }, allow_nil: true
  validates :proc_rest, inclusion: { in: proc { |*_| %w[p q] } }, allow_nil: true
  validates :proc_new_rest, inclusion: { in: Proc.new { |*_| %w[m n] } }, allow_nil: true
  validates :shadowed_rest, inclusion: { in: ->(*_) { %w[a b].map { |_| _.upcase } } }, allow_nil: true
  validates :paren_rest, inclusion: { in: (->(*) { %w[a b] }) }, allow_nil: true
  validates :paren_numbered, inclusion: { in: (-> { _1.allowed_moods }) }, allow_nil: true

  def allowed_moods
    %w[happy calm]
  end
"#;

fn rest_shapes_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", REST_SHAPES_COLUMNS)
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n",
            REST_SHAPES_MODEL,
        )
}

#[test]
fn unused_rest_param_callable_shapes_validate_on_ruby() {
    let warnings = rest_shapes_app().ingest_warnings();
    assert!(
        !warnings.iter().any(|w| w.contains("inclusion: in") || w.contains("exclusion: in")),
        "{warnings:#?}"
    );
    let run = rest_shapes_app().run_ruby(
        r##"
Db.configure(":memory:")
Schema.statements.each { |sql| Db.exec(sql) }
def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end
base = { title: "Rest", body: "A body long enough to validate." }
check("named rest ok", Article.new(**base, named_rest: "a").valid?, true)
check("named rest bad", Article.new(**base, named_rest: "z").valid?, false)
check("exclusion rest ok", Article.new(**base, excluded_word: "member").valid?, true)
check("exclusion rest bad", Article.new(**base, excluded_word: "admin").valid?, false)
check("record + rest ok", Article.new(**base, record_rest: "happy").valid?, true)
check("record + rest bad", Article.new(**base, record_rest: "sad").valid?, false)
check("lambda rest ok", Article.new(**base, lam_rest: "x").valid?, true)
check("lambda rest bad", Article.new(**base, lam_rest: "z").valid?, false)
check("proc named rest ok", Article.new(**base, proc_rest: "p").valid?, true)
check("proc named rest bad", Article.new(**base, proc_rest: "z").valid?, false)
check("Proc.new named rest ok", Article.new(**base, proc_new_rest: "m").valid?, true)
check("Proc.new named rest bad", Article.new(**base, proc_new_rest: "z").valid?, false)
check("inner lambda shadows _ ok", Article.new(**base, shadowed_rest: "A").valid?, true)
check("inner lambda shadows _ bad", Article.new(**base, shadowed_rest: "a").valid?, false)
check("parenthesized rest ok", Article.new(**base, paren_rest: "a").valid?, true)
check("parenthesized rest bad", Article.new(**base, paren_rest: "z").valid?, false)
check("parenthesized numbered ok", Article.new(**base, paren_numbered: "happy").valid?, true)
check("parenthesized numbered bad", Article.new(**base, paren_numbered: "sad").valid?, false)
puts "rest shapes passed"
"##,
    );
    run.assert_passes();
    assert!(run.stdout.contains("rest shapes passed"), "{}", run.stdout);
}

#[test]
fn disallowed_rest_param_callables_stay_reported_as_gaps() {
    let cases = [
        ("two_required", "validates :mood, inclusion: { in: ->(a, b, *) { %w[a b] } }"),
        ("reads_rest", "validates :mood, inclusion: { in: ->(*args) { args.first.allowed_moods } }"),
        ("writes_rest", "validates :mood, inclusion: { in: ->(*args) { args = 1; %w[a b] } }"),
        ("op_assign_rest", "validates :mood, inclusion: { in: ->(*args) { args ||= []; %w[a b] } }"),
        ("rescue_binds_rest", "validates :mood, inclusion: { in: ->(*args) { begin; %w[a b]; rescue => args; []; end } }"),
        ("defined_reads_rest", "validates :mood, inclusion: { in: ->(*args) { defined?(args.first) ? %w[a b] : [] } }"),
        ("pattern_binds_rest", "validates :mood, inclusion: { in: ->(*args) { case [1]; in *args; %w[a b]; end } }"),
        ("default_reads_outer_rest", "validates :mood, inclusion: { in: ->(*args) { ->(x = args, *args) { x }.call } }"),
        ("post_param", "validates :mood, inclusion: { in: ->(*, last) { %w[a b] } }"),
        ("destructured_post_param", "validates :mood, inclusion: { in: ->(*, (a, b)) { %w[a b] } }"),
        ("proc_destructured_post_param", "validates :mood, inclusion: { in: proc { |*, (a, b)| %w[a b] } }"),
        ("implicit_self", "validates :mood, inclusion: { in: ->(*) { allowed_moods } }"),
        ("defined_implicit_self", "validates :mood, inclusion: { in: ->(*) { defined?(allowed_moods.first) ? %w[a b] : [] } }"),
        ("method_ref_implicit_self", "validates :mood, inclusion: { in: ->(*) { %w[a b].select(&method(:ok?)) } }"),
        ("ivar_read", "validates :mood, inclusion: { in: ->(*) { @cached } }"),
        ("ivar_op_assign", "validates :mood, inclusion: { in: ->(*) { @cached ||= %w[a b] } }"),
        ("ivar_multi_assign", "validates :mood, inclusion: { in: ->(*) { @a, @b = [1, 2]; %w[a b] } }"),
        ("return_jump", "validates :mood, inclusion: { in: ->(*) { return %w[a b] } }"),
        ("next_jump", "validates :mood, inclusion: { in: ->(*) { next %w[a b] } }"),
        ("break_jump", "validates :mood, inclusion: { in: ->(*) { break %w[a b] } }"),
        ("redo_jump", "validates :mood, inclusion: { in: ->(*) { %w[a b].each { |x| redo if x.nil? } } }"),
        ("super_call", "validates :mood, inclusion: { in: ->(*) { super() } }"),
        ("record_reassigned", "validates :mood, inclusion: { in: ->(r, *) { r = r.owner; r.allowed } }"),
        ("record_defined", "validates :mood, inclusion: { in: ->(r, *) { defined?(r) ? %w[a] : %w[b] } }"),
        ("record_defined_call", "validates :mood, inclusion: { in: ->(r, *) { defined?(r.allowed) ? %w[a] : %w[b] } }"),
        ("parenthesized_two_numbered", "validates :mood, inclusion: { in: (-> { [_1, _2] }) }"),
    ];
    for (label, rule) in cases {
        let model = format!(
            "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n  def self.allowed_moods = %w[a b]\n  def self.ok?(v) = !v.nil?\n  {rule}\n"
        );
        let diags = emit_and_run::real_blog()
            .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|", "create_table \"articles\", force: :cascade do |t|\n    t.string \"mood\"")
            .edit("app/models/article.rb", "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n", &model)
            .ingest_diagnostics();
        let errors: Vec<&str> = diags
            .iter()
            .filter(|d| d.severity == roundhouse::diagnostic::Severity::Error)
            .map(|d| d.message.as_str())
            .collect();
        assert!(errors.is_empty(), "{label}: unexpected ingest/parse error: {errors:#?}");
        assert!(
            diags.iter().any(|d| d.severity == roundhouse::diagnostic::Severity::Warning && d.message.contains("inclusion: in")),
            "{label}: expected `inclusion: in` gap warning, got {diags:#?}"
        );
    }
}

#[test]
fn unused_rest_param_emits_cleanly_on_strict_target() {
    let overlay = || {
        emit_and_run::real_blog()
            .edit(
                "db/schema.rb",
                "create_table \"articles\", force: :cascade do |t|",
                "create_table \"articles\", force: :cascade do |t|\n    t.string \"locale\"",
            )
            .edit(
                "app/models/article.rb",
                "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n",
                "class Article < ApplicationRecord\n  has_many :comments, dependent: :destroy\n  validates :locale, inclusion: { in: ->(*) { %w[en ar] } }\n",
            )
    };
    let ingest_warnings = overlay().ingest_warnings();
    assert!(
        !ingest_warnings.iter().any(|w| w.contains("validates :locale") || w.contains("inclusion: in")),
        "{ingest_warnings:#?}"
    );
    let (_emitted, errors) = overlay().emit(roundhouse::project::BuildTarget::Rust);
    assert!(errors.is_empty(), "{errors:#?}");
    let emit_warnings: Vec<String> = overlay()
        .emit_warnings(roundhouse::project::BuildTarget::Rust)
        .into_iter()
        .map(|d| d.message)
        .filter(|m| m.starts_with("validates :"))
        .collect();
    assert!(emit_warnings.is_empty(), "{emit_warnings:#?}");
}
