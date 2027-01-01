//! A class-body statement that touches a class's own state (`@x`, `@@x`)
//! runs in the emitted class, where it stands, whatever its shape, or is an
//! error. These were dropped with no diagnostic: `@l << 1`,
//! `@h[:n][:x] ||= 1`, `@@n += 1`, and any of them inside an `if`, a loop or
//! another call. The expected values are Ruby's.

use super::emit_and_run::{real_blog, Overlay};
use roundhouse::project::BuildTarget;

const PLAIN: &str = r#"class Gauge
  @l = []
  @l << 1
  @before = @l.size
  @l.push(2)
  @after = @l.size
  @h = { n: {} }
  @h[:a] = 1
  @h[:b] ||= 2
  @h[:a] += 10
  @h[:b] &&= 20
  @h[:n][:x] ||= 3
  @o = Struct.new(:x).new
  @o.x ||= 4
  @o.x += 1
  @h[:c] = 5 if @l.any?
  unless @l.empty?
    @l << 3
  end
  case @l.size
  when 3 then @l << 4
  end
  while @l.size < 6
    @l << 9
  end
  begin
    @l << 10
  rescue StandardError
    @l << 11
  end
  [5, 6].each { |x| @l << x }
  @l&.push(7)
  @first, @second = 1, 2
  3.times { |x| @l << x }
  1.upto(2) { |x| @l << x }
  %w[a].map(&:upcase).each { |x| @l << x }
  wrapped = Array(@l << 8)
  Object.new.tap { @l << 12 }
  loop do
    @l << 13
    break
  end

  # Not statements of this object's state: left to their own rules.
  class << self
    def seen = [@l, @before, @after, @h, @o.x, @first, @second]
  end

  class Inner
    @l = []
    @l << 1
    def self.seen = @l
  end
end
"#;

const COUNTERS: &str = r#"class Counter
  @@n = 1
  @@n += 1
  @@n &&= 3
  @@none = nil
  @@none ||= 2
  @@h = { n: {} }
  @@h[:n][:x] = 3
  def self.seen = [@@n, @@none, @@h]
end
"#;

const STAMPED: &str = r#"module Stamped
  extend ActiveSupport::Concern
  included do
    @stamps = { n: {} }
    @stamps[:n][:x] = 1 if true
  end
end
"#;

fn overlay() -> Overlay {
    real_blog()
        .write("app/services/gauge.rb", PLAIN)
        .write("app/services/tally.rb", "module Tally\n  @l = []\n  @l << 1\n  def self.seen = @l\nend\n")
        .write("app/models/concerns/stamped.rb", STAMPED)
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "class Article < ApplicationRecord\n  include Stamped\n  @kinds = {}\n  %w[a b].each { |k| @kinds[k] = 1 }\n  @nested = { n: {} }\n  @nested[:n][:x] ||= 2\n  def self.seen = [@kinds, @nested, @stamps]\n",
        )
}

#[test]
fn a_statement_that_changes_class_state_runs_where_it_stands() {
    overlay()
        .write("app/services/counter.rb", COUNTERS)
        .run_ruby(
            r##"def check(got, want) = got == want || raise("#{got.inspect} is not #{want.inspect}")
check Gauge.seen, [[1, 2, 3, 4, 9, 9, 10, 5, 6, 7, 0, 1, 2, 1, 2, "A", 8, 12, 13], 1, 2, { n: { x: 3 }, a: 11, b: 20, c: 5 }, 5, 1, 2]
check Gauge::Inner.seen, [1]
check Tally.seen, [1]
check Counter.seen, [3, 2, { n: { x: 3 } }]
check Article.seen, [{ "a" => 1, "b" => 1 }, { n: { x: 2 } }, { n: { x: 1 } }]
puts "ran"
"##,
        )
        .assert_passes();
}

/// What cannot be placed says so; it used to be dropped.
#[test]
fn a_state_statement_that_cannot_run_is_an_error() {
    for (body, why) in [
        ("  def self.one = 1\n  @@n = nil\n  @@n ||= one\n", "class-variable initializer with a non-literal value"),
        ("  class << self\n    @l = []\n  end\n", "it changes the singleton class's own state"),
        ("  k = :a\n  @h = {}\n  @h[k] = 1\n", "it shares a local with a statement of the class body"),
    ] {
        let (_emitted, errors) =
            real_blog().write("app/services/gauge.rb", &format!("class Gauge\n{body}end\n")).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains(why)), "{why}: {errors:#?}");
    }
}

/// The same for a model, whose `@x` statements run too.
#[test]
fn a_model_statement_reading_a_body_local_is_an_error() {
    let (_emitted, errors) = real_blog()
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  k = :a\n  @h = { k => 1 }\n")
        .emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("it shares a local with a statement of the class body")), "{errors:#?}");
}

/// Which statements run is decided twice: from the syntax for a plain class
/// (`runs_for_state`), from the IR for a model (`touches_class_state`). One
/// table of shapes through both, so that the two cannot drift apart.
const SHAPES: &[(&str, &str)] = &[
    ("@probe << 1", "[1]"),
    ("@probe.push(1)", "[1]"),
    ("@probe += [1]", "[1]"),
    ("@probe[0] ||= 1", "[1]"),
    ("@probe[0], @probe[1] = 1, 2", "[1, 2]"),
    ("@probe&.push(1)", "[1]"),
    ("(@probe << 1)", "[1]"),
    ("!(@probe << 1)", "[1]"),
    ("[@probe << 1]", "[1]"),
    ("\"a#{@probe << 1}\"", "[1]"),
    ("filled = @probe << 1", "[1]"),
    ("@probe << 1 if true", "[1]"),
    ("case 1\nwhen 1 then @probe << 1\nend", "[1]"),
    ("true && @probe << 1", "[1]"),
    ("while @probe.size < 2\n  @probe << 1\nend", "[1, 1]"),
    ("for x in [1, 2]\n  @probe << x\nend", "[1, 2]"),
    ("begin\n  raise \"a\"\nrescue => e\n  @probe << e.message\nend", "[\"a\"]"),
    ("[1].each { |x| @probe << x }", "[1]"),
    ("2.times { |x| @probe << x }", "[0, 1]"),
    ("%w[a].map(&:upcase).each { |x| @probe << x }", "[\"A\"]"),
    ("Object.new.tap { @probe << 1 }", "[1]"),
    ("self.tap { @probe << 1 }", "[1]"),
    ("loop do\n  @probe << 1\n  break\nend", "[1]"),
    ("puts(@probe << 1) if false\n@probe << 2", "[2]"),
    ("Array(@probe << 1)", "[1]"),
    ("instance_eval { @probe << 1 }", "[1]"),
    // `defined?` does not evaluate its operand, and still names the state.
    ("key = defined?(@probe.size)\n@probe << key", "[\"method\"]"),
];

fn indented(body: &str) -> String {
    body.lines().map(|line| format!("  {line}\n")).collect()
}

fn with_shapes(shapes: &[(&str, &str)]) -> Overlay {
    shapes.iter().enumerate().fold(real_blog(), |app, (i, (body, _))| {
        let body = indented(&format!("@probe = []\n{body}\ndef self.seen = @probe"));
        app.write(&format!("app/services/plain_shape{i}.rb"), &format!("class PlainShape{i}\n{body}end\n")).write(
            &format!("app/models/model_shape{i}.rb"),
            &format!("class ModelShape{i} < ApplicationRecord\n  self.table_name = \"articles\"\n{body}end\n"),
        )
    })
}

#[test]
fn a_plain_class_and_a_model_run_the_same_statements() {
    let checks: String = SHAPES
        .iter()
        .enumerate()
        .map(|(i, (_, want))| {
            format!("[PlainShape{i}, ModelShape{i}].each {{ |c| raise \"#{{c}}: #{{c.seen.inspect}}\" unless c.seen == {want} }}\n")
        })
        .collect();
    with_shapes(SHAPES).run_ruby(&format!("{checks}puts \"ran\"\n")).assert_passes();
}

#[test]
fn a_plain_class_and_a_model_refuse_the_same_statements() {
    const REFUSED: &[(&str, &str)] = &[("key = 1\n@probe << key", ""), ("key = 1\n[2].each { |x| @probe << x + key }", "")];
    let (_emitted, app, errors) = with_shapes(REFUSED).emit_with_app(BuildTarget::Ruby);
    let errors: Vec<String> = errors.iter().map(|d| d.render(&app.sources)).collect();
    for i in 0..REFUSED.len() {
        for file in [format!("plain_shape{i}.rb"), format!("model_shape{i}.rb")] {
            assert!(errors.iter().any(|e| e.contains(&file)), "{file} is not refused: {errors:#?}");
        }
    }
}

/// A local the statement binds itself is not a local of the class body, even
/// under the same name.
#[test]
fn a_statement_with_its_own_locals_runs() {
    const SHAPES: &[(&str, &str)] = &[
        ("x = :unused\n@probe = [1].map { |x| x }", "[1]"),
        ("x = :unused\n[1].each { |x| @probe << x }", "[1]"),
        ("x = :unused\n[1].each { |y; x| x = y\n  @probe << x }", "[1]"),
        ("x = :unused\n->(x) { @probe << x }.call(1) if true", "[1]"),
        ("[[1, 2]].each { |a, b| @probe.push(a, b) }", "[1, 2]"),
        ("[1].each do |v|\n  a, b = v, v\n  @probe.push(a, b)\nend", "[1, 1]"),
    ];
    let checks: String = SHAPES
        .iter()
        .enumerate()
        .map(|(i, (_, want))| {
            format!("[PlainShape{i}, ModelShape{i}].each {{ |c| raise \"#{{c}}: #{{c.seen.inspect}}\" unless c.seen == {want} }}\n")
        })
        .collect();
    with_shapes(SHAPES).run_ruby(&format!("{checks}puts \"ran\"\n")).assert_passes();
}

#[test]
fn a_statement_reading_a_local_bound_outside_it_is_an_error() {
    const REFUSED: &[(&str, &str)] = &[
        ("key, unused = [1, 2]\n@probe, @other = key, 3", ""),
        ("key, unused = [1, 2]\n@probe << key", ""),
        ("key = 1\nkey += 1\n@probe << key", ""),
        ("key = 1\n[2].each { |x| key += x\n  @probe << key }", ""),
    ];
    let (_emitted, app, errors) = with_shapes(REFUSED).emit_with_app(BuildTarget::Ruby);
    let errors: Vec<String> = errors.iter().map(|d| d.render(&app.sources)).collect();
    for i in 0..REFUSED.len() {
        for file in [format!("plain_shape{i}.rb"), format!("model_shape{i}.rb")] {
            assert!(errors.iter().any(|e| e.contains(&file)), "{file} is not refused: {errors:#?}");
        }
    }
}

/// Locals only statements that run name, as written, are Ruby's own affair.
#[test]
fn statements_that_run_may_name_the_same_locals() {
    const SHAPES: &[(&str, &str)] = &[
        ("for x in [1]\n  @probe << x\nend\nfor x in [2]\n  @probe << x\nend", "[1, 2]"),
        ("@probe << (t = 1\n  t + 1)\n@probe << (t = 5\n  t + 1)", "[2, 6]"),
        ("@probe << 1 if (m = 1)\n@probe << 2 if (m = 2)", "[1, 2]"),
        ("@probe << (key = 1)\n@probe << key", "[1, 1]"),
        ("@probe << (key ||= 1)", "[1]"),
    ];
    let checks: String = SHAPES
        .iter()
        .enumerate()
        .map(|(i, (_, want))| {
            format!("[PlainShape{i}, ModelShape{i}].each {{ |c| raise \"#{{c}}: #{{c.seen.inspect}}\" unless c.seen == {want} }}\n")
        })
        .collect();
    with_shapes(SHAPES).run_ruby(&format!("{checks}puts \"ran\"\n")).assert_passes();
}

/// A block's own `x` is not the `x` a constant is built from.
#[test]
fn a_block_parameter_is_not_the_constants_local() {
    real_blog()
        .write("app/services/gauge.rb", "class Gauge\n  x = :unused\n  X = x\n  @l = []\n  [1].each { |x| @l << x }\n  def self.seen = [X, @l]\nend\n")
        .run_ruby("raise Gauge.seen.inspect unless Gauge.seen == [:unused, [1]]\nputs \"ran\"\n")
        .assert_passes();
}

/// A model does not run `@@` statements, so a local one of them sets is missing.
#[test]
fn a_model_statement_sharing_a_local_with_a_class_variable_statement_is_an_error() {
    for first in ["key = (@@seed = 1)", "@@n = 0\n  key = (@@n += 1)", "[key = 1, @@z = 2]"] {
        let body = format!("class Article < ApplicationRecord\n  @probe = []\n  {first}\n  @probe << key\n");
        let (_emitted, errors) = real_blog()
            .edit("app/models/article.rb", "class Article < ApplicationRecord\n", &body)
            .emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("it shares a local")), "{first}: {errors:#?}");
    }
}

/// A load hook's block has locals of its own, apart from the model body's.
#[test]
fn a_load_hooks_local_is_not_the_model_bodys() {
    real_blog()
        .write("config/initializers/review.rb", "ActiveSupport.on_load(:review) do\n  @probe = [key = 2]\nend\n")
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "class Article < ApplicationRecord\n  key = :unused\n  ActiveSupport.run_load_hooks(:review, self)\n  def self.probe = @probe\n",
        )
        .run_ruby("raise Article.probe.inspect unless Article.probe == [2]\nputs \"ran\"\n")
        .assert_passes();
}

/// Refusals only a plain class can raise.
#[test]
fn a_statement_that_would_read_the_wrong_value_is_an_error() {
    for (body, why) in [
        // A constant replays its locals' writes, so a state statement cannot also own one.
        ("  x = 1\n  x, @a = 2, 3\n  SNAP = x\n", "it shares a local"),
        // The branch that does not run must still find what the body set above.
        ("  key = 1\n  @flag = false\n  @l = []\n  if @flag\n    key = 2\n  else\n    @l << key\n  end\n", "it shares a local"),
        ("  x = 1\n  x = (@a = 2)\n  SNAP = x\n", "it shares a local"),
        // A read above the first write is `nil`, not of the type written below it.
        ("  @seen = @x.respond_to?(:to_ary) ? 1 : 2\n  @x = []\n", "@x has no known type"),
    ] {
        let (_emitted, errors) =
            real_blog().write("app/services/gauge.rb", &format!("class Gauge\n{body}end\n")).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains(why)), "{why}: {errors:#?}");
    }
}
