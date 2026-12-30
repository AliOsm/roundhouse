#[test]
fn rust_generic_calls_bind_defaults_and_evaluate_keywords_in_source_order() {
    let source = br#"
class Box
  def initialize(item, others = []); @item = item; @others = others; end
  def put(first:, second:); @item = first; end
  def value; @item; end
  def read; @others; end
  def take(first:, second:); first; end
end
class Holder
  def initialize(b); @b = b; end
  def update; @b = Box.new(1); @b.put(second: @b.value, first: 2); @b.value; end
end
class Counter
  def initialize(x); @x = x; end
  def next; @x = @x + 1; @x; end
  def self.update
    b = Box.new(1)
    b.put(second: b.value, first: 2)
    b.value
  end
  def self.defaults; Box.new(1).read; end
  def run(box); box.take(second: self.next, first: self.next); end
  def chained; Box.new(self.next).take(second: self.next, first: self.next); end
end
"#;
    let sig = r#"
class Box[T]
  @item: T
  @others: Array[T]
  def initialize: (T item, ?Array[T] others) -> void
  def put: (first: T, second: T) -> void
  def value: () -> T
  def read: () -> Array[T]
  def take: (first: T, second: T) -> T
end
class Holder
  @b: Box[Integer]
  def initialize: (Box[Integer] b) -> void
  def update: () -> Integer
end
class Counter
  @x: Integer
  def initialize: (Integer x) -> void
  def next: () -> Integer
  def self.update: () -> Integer
  def self.defaults: () -> Array[Integer]
  def run: (Box[Integer] box) -> Integer
  def chained: () -> Integer
end
"#;
    let classes = parse_library_with_rbs(source, sig, "calls.rb").unwrap();
    let mut rs = rust::emit_library_classes(&classes).unwrap();
    rs.push_str(
        r#"
fn main() {
    assert_eq!(Counter::update(), 2);
    assert_eq!(Holder::new(Box::new(0, vec![])).update(), 2);
    assert!(Counter::defaults().is_empty());
    let mut counter = Counter::new(0);
    assert_eq!(counter.run(Box::new(1, vec![])), 2);
    assert_eq!(counter.x, 2);
    assert_eq!(counter.chained(), 5);
    assert_eq!(counter.x, 5);
}
"#,
    );
    let dir = scratch::dir("rust-generic-calls");
    std::fs::write(dir.join("main.rs"), rs).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}

#[test]
fn rust_keyword_calls_pass_blocks_after_evaluating_arguments() {
    // All eight combinations share a compiler and an executable. The
    // counter captures evaluation order, yield count and yielded value.
    let mut rs = String::new();
    let mut checks = String::new();
    for declared in [false, true] {
        let block = if declared { " { (T) -> void }" } else { "" };
        let name = if declared { "declared" } else { "inferred" };
        let mut source = String::from(r#"
class Box
  def initialize(item); @item = item; end
  def visit(first:, second:); yield first; end
end
class Counter
  def initialize(x); @x = x; @calls = 0; @seen = 0; end
  def step; @x = @x + 1; @x; end
"#);
        let mut sig = format!(r#"
class Box[T]
  @item: T
  def initialize: (T item) -> void
  def visit: (first: T, second: T){block} -> void
end
class Counter
  @x: Integer
  @calls: Integer
  @seen: Integer
  def initialize: (Integer x) -> void
  def step: () -> Integer
"#);
        for (method, receiver, args, expected) in [
            ("ordered", "box", "first: self.step, second: self.step", (2, 1, 1)),
            ("reversed", "box", "second: self.step, first: self.step", (2, 1, 2)),
            ("computed", "Box.new(self.step)", "first: self.step, second: self.step", (3, 1, 2)),
            ("both", "Box.new(self.step)", "second: self.step, first: self.step", (3, 1, 3)),
        ] {
            source += &format!("  def {method}(box)\n    {receiver}.visit({args}) {{ |x| @calls += 1; @seen = x }}\n  end\n");
            sig += &format!("  def {method}: (Box[Integer] box) -> void\n");
            checks += &format!(r#"
    let mut c = {name}::Counter::new(0);
    c.{method}({name}::Box::new(0));
    assert_eq!((c.x, c.calls, c.seen), {expected:?});
"#);
        }
        source += "  def capture(box)\n    __rh_arg0 = 99\n    box.visit(second: 2, first: 1) { |x| @seen = __rh_arg0 }\n    @seen\n  end\n";
        sig += "  def capture: (Box[Integer] box) -> Integer\n";
        checks += &format!("    assert_eq!({name}::Counter::new(0).capture({name}::Box::new(0)), 99);\n");
        source += "end\n";
        sig += "end\n";
        let classes = parse_library_with_rbs(source.as_bytes(), &sig, "blocks.rb").unwrap();
        let code = rust::emit_library_classes(&classes).unwrap();
        rs += &format!("mod {name} {{\n{code}\n}}\n");
    }
    rs += &format!("fn main() {{\n{checks}\n}}");
    let dir = scratch::dir("rust-generic-keyword-blocks");
    std::fs::write(dir.join("main.rs"), rs).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}

// Compile the actual emitted library against the test binary's serde dependencies.
mod generic_readers {
    include!("rbs_generic_readers.inc");
}

#[test]
fn rust_generic_returns_box_only_at_an_untyped_boundary() {
    let source = br#"class Reading
 def initialize(x); @x=x; end
 def typed; @x; end
 def raw; @x; end
 def explicit; return @x; end
 def via; self.typed; end
 def argument(x); x; end
 def choose(flag,x); if flag; @x; else; x; end; end
end
class MixedReading
 def initialize(item,x); @item=item; @x=x; end
 def raw; @x; end
end
"#;
    let sig = r#"class Reading[T]
 @x: T
 def initialize: (T x) -> void
 def typed: () -> T
 def raw: () -> untyped
 def explicit: () -> untyped
 def via: () -> untyped
 def argument: (T x) -> untyped
 def choose: (bool flag, T x) -> untyped
end
class MixedReading[T]
 @item: T
 @x: (T | String)
 def initialize: (T item, (T | String) x) -> void
 def raw: () -> untyped
end
"#;
    let classes = parse_library_with_rbs(source, sig, "readers.rb").unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert_eq!(code.trim(), include_str!("rbs_generic_readers.inc").trim());
    let reading = generic_readers::Reading::new(42_i64);
    assert_eq!(reading.typed(), 42);
    assert_eq!(reading.raw(), serde_json::json!(42));
    assert_eq!(reading.explicit(), reading.raw());
    assert_eq!(reading.via(), reading.raw());
    assert_eq!(reading.argument(7), serde_json::json!(7));
    assert_eq!(reading.choose(true, 7), reading.raw());
    assert_eq!(reading.choose(false, 7), reading.argument(7));
    let words = generic_readers::Reading::new(vec!["x".to_owned()]);
    assert_eq!(words.raw(), serde_json::json!(["x"]));
    let empty = generic_readers::Reading::new(None::<i64>);
    assert!(empty.raw().is_null());
    let mixed = generic_readers::MixedReading::new(1, serde_json::json!("word"));
    assert_eq!(mixed.raw(), serde_json::json!("word"));
    assert_eq!(mixed.raw(), mixed.x);
}
