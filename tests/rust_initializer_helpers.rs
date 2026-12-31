use roundhouse::{emit::rust, runtime_src::parse_library_with_rbs};
use std::process::Command;

#[path = "support/scratch.rs"]
mod scratch;

#[test]
fn helpers_observe_the_same_receiver_throughout_initialize() {
    let source = br#"
class Label
  def initialize(text)
    @text = text
    remember
  end
  def remember
    @size = @text.size
    nil
  end
end
class Bucket
  def initialize(owner, instance)
    @owner = owner
    @count = instance
    step
    @snapshot = @count
    if instance == -4
      [1].each { return finish }
      advance
    end
    if instance == -5
      [1].each { [2].each { return finish } }
      advance
    end
    ["x"].each { advance } if instance == -6
    if instance == -7
      items = [1, 2]
      items.each { return finish }
      advance
    end
    return finish if instance == 0
    return if instance == -1
    return (return finish if instance == -3) if instance < -2
    advance if instance > 0
  end

  def step; self.after_initialize; end
  def after_initialize; advance; end
  def finish; advance; @count; end
  def __rh_initialize; 17; end

  def advance
    @count += 1
    nil
  end
end
"#;
    let rbs = r#"
class Label
  @text: String
  @size: Integer
  def initialize: (String text) -> void
  def remember: () -> void
end
class Bucket[T]
  @owner: T
  @count: Integer
  @snapshot: Integer
  def initialize: (T owner, Integer instance) -> void
  def step: () -> void
  def after_initialize: () -> void
  def finish: () -> Integer
  def __rh_initialize: () -> Integer
  def advance: () -> void
end
"#;
    let classes = parse_library_with_rbs(source, rbs, "bucket.rb").unwrap();
    let mut rs = rust::emit_library_classes(&classes).unwrap();
    rs.push_str(
        r#"
#[derive(Clone)]
struct Owner(i64);
fn main() {
    let label = Label::new("hello");
    assert_eq!(label.size, 5);
    assert_eq!(label.text, "hello");
    let bucket = Bucket::new(Owner(7), 10);
    assert_eq!(bucket.owner.0, 7);
    assert_eq!(bucket.snapshot, 11);
    assert_eq!(bucket.count, 12);
    assert_eq!(bucket.__rh_initialize(), 17);
    let stopped = Bucket::new(Owner(8), 0);
    assert_eq!((stopped.owner.0, stopped.snapshot, stopped.count), (8, 1, 2));
    assert_eq!(Bucket::new(Owner(8), -1).count, 0);
    assert_eq!(Bucket::new(Owner(8), -3).count, -1);
    // finish runs once and returns from initialize, skipping the final advance.
    let from_block = Bucket::new(Owner(8), -4);
    assert_eq!((from_block.snapshot, from_block.count), (-3, -2));
    assert_eq!(Bucket::new(Owner(8), -5).count, -3);
    assert_eq!(Bucket::new(Owner(8), -6).count, -4);
    assert_eq!(Bucket::new(Owner(8), -7).count, -5);
    let skipped = Bucket::new(Owner(9), -2);
    assert_eq!((skipped.snapshot, skipped.count), (-1, -1));
}
"#,
    );
    compile_and_run(&rs);
}

#[test]
fn initializer_returns_cannot_stop_at_a_closure_boundary() {
    let rbs = r#"
class Counter
  @count: Integer
  def initialize: (Array[Integer]? values, Array[Integer] | Integer raw) -> void
  def bump: () -> Integer
end
"#;
    for block in [
        r#"["x"].each { return bump }"#,
        "values.each { return bump }",
        r#"callback = -> { ["x"].each { return } }; values.each { return bump }"#,
        "raw.each { return bump } if raw.is_a?(Array)",
        "items = raw; items.each { return bump } if items.is_a?(Array)",
        "items = raw; items.each { [1].each { return bump } } if items.is_a?(Array)",
        "{a: 1}.each { |k, v| return bump }",
        "[1].map { return bump }",
        r#"["x"].each { return }"#,
        r#"[1].each { ["x"].each { return bump } }"#,
        r#"["x"].each { [1].each { return bump } }"#,
    ] {
        let source = format!(r#"
class Counter
  def initialize(values, raw)
    @count = 0
    bump
    {block}
    bump
  end
  def bump; @count += 1; @count; end
end
"#);
        let classes = parse_library_with_rbs(source.as_bytes(), rbs, "counter.rb").unwrap();
        let err = rust::emit_library_classes(&classes).expect_err(block);
        assert!(err.contains("initialize: return from a block"), "{block}: {err}");
    }
}

#[test]
fn initializer_keeps_field_ownership_and_lambda_local_returns() {
    let source = r#"
class Sample
  def initialize(values)
    @values = values
    @count = 0
    bump
    unused = -> { ["x"].each { return } }
    callback = -> { ["x"].each { return }; bump }
    callback.call
    @values
    number = -> { ["x"].each { return 7 if values.length == 1 }; 9 }
    bump if number.call == 7
    return @values if values.length == 1
    return (@count == 1 ? @values : values) if values.length == 2
    bump
    @values
  end
  def bump; @count += 1; @count; end
end
"#;
    let rbs = r#"
class Sample
  @values: Array[Integer]
  @count: Integer
  def initialize: (Array[Integer] values) -> void
  def bump: () -> Integer
end
"#;
    let emit = |code: &str| {
        let classes = parse_library_with_rbs(code.as_bytes(), rbs, "sample.rb").unwrap();
        rust::emit_library_classes(&classes)
    };
    let mut rs = emit(source).unwrap();
    assert!(!rs.contains("self.values.clone();"), "{rs}");
    rs.push_str(r#"
fn main() {
    let sample = Sample::new(vec![1]);
    assert_eq!(sample.values, vec![1]);
    assert_eq!(sample.count, 2);
    let branch = Sample::new(vec![1, 2]);
    assert_eq!(branch.values, vec![1, 2]);
    assert_eq!(branch.count, 1);
    let implicit = Sample::new(vec![]);
    assert_eq!(implicit.count, 2);
}
"#);
    compile_and_run(&rs);

    // A closure inside a lambda must not silently swallow its return.
    let trapped = source.replace(r#"["x"].each { return }; bump"#, "[1].map { return }; bump");
    let err = emit(&trapped).unwrap_err();
    assert!(err.contains("lambda: return from a block"), "{err}");
}

#[test]
fn receiver_initializer_discards_results_but_keeps_effects_and_callback_values() {
    let rbs = r#"
class Sample[T]
  @owner: T
  @label: String
  @values: Array[Integer]
  @count: Integer
  def initialize: (T owner, Array[Integer] values, String label, bool flag) -> void
  def bump: () -> Integer
end
"#;
    // Run each shape as the actual tail of initialize, with both branch outcomes.
    for (tail, yes, no) in [
        ("return [@values]", 1, 1),
        ("[[x = bump], {y: (y = bump)}]; @count = x + y", 5, 5),
        ("return [[@values, bump], {x: @values, y: bump}]", 3, 3),
        ("if flag; @values; else; bump; end", 1, 2),
        (r#"if flag; "a"; else; "v#{bump}"; end"#, 1, 2),
        (r#"if flag; "v#{bump}"; else; "a"; end"#, 2, 1),
        ("case @count; when 1; bump; end", 2, 2),
        ("@count = flag ? 7 : 9", 7, 9),
        (r#"callback = -> { return "a" if flag; "b" }; bump if callback.call == "a""#, 2, 1),
        (r#"callback = -> { return label if flag; "b" }; bump if callback.call == "a""#, 2, 1),
        (r#"callback = -> { return "b" if flag; label }; bump if callback.call == "a""#, 1, 2),
        (r#"callback = -> { return "b" if flag; @label }; bump if callback.call == "a""#, 1, 2),
        ("@values.each { |n| if flag; @values; else; bump; end }", 1, 4),
        ("__rh_index = 7; @values.each { |n| __rh_index = n }; @count = __rh_index", 2, 2),
        ("@values.each { |n| bump; return if flag && n > 0 }; bump", 3, 5),
        ("@values.each { |n| next if n == 0; bump }", 3, 3),
    ] {
        let source = format!(r#"
class Sample
  def initialize(owner, values, label, flag)
    @owner = owner
    @label = label
    @values = values
    @count = 0
    bump
    {tail}
  end
  def bump; @count += 1; @count; end
end
"#);
        let classes = parse_library_with_rbs(source.as_bytes(), rbs, "sample.rb").unwrap();
        let mut rs = rust::emit_library_classes(&classes).unwrap();
        rs.push_str(&format!(r#"
fn main() {{
    for (flag, expected) in [(true, {yes}), (false, {no})] {{
        let sample = Sample::new(42, vec![0, 1, 2], "a", flag);
        assert_eq!(sample.values, vec![0, 1, 2]);
        assert_eq!(sample.count, expected);
    }}
}}
"#));
        compile_and_run(&rs);
    }
}

#[test]
fn initializer_each_keeps_in_place_mutation_but_rejects_rebinding_the_array() {
    let rbs = r#"
class Sample
  @values: Array[Integer]
  @count: Integer
  def initialize: (Array[Integer] values) -> void
  def replace: () -> Integer
  def relay: () -> Integer
  def visit: () -> Integer
end
"#;
    let emit = |body: &str| {
        let source = format!(r#"
class Sample
  def initialize(values)
    @values = values
    @count = 0
    @values.each {{ {body} }}
  end
  def replace; @values = [9]; @count; end
  def relay; self.replace; end
  def visit; @count += 1; @values.push(9) if @count == 1; @count; end
end
"#);
        let classes = parse_library_with_rbs(source.as_bytes(), rbs, "sample.rb").unwrap();
        rust::emit_library_classes(&classes)
    };
    for body in [
        "replace", "|n| relay", "visit; @values = [9]",
        "visit; cb = -> { @values = [9]; nil }; cb.call",
        "visit; cb = -> { replace }; other = cb; other.call",
    ] {
        let err = emit(body).expect_err(body);
        assert!(err.contains("reassigning @values during @values.each"), "{body}: {err}");
    }
    for body in ["visit", "visit; unused = -> { @values = [9]; nil }", "unused = -> { replace }; visit"] {
        let mut rs = emit(body).unwrap();
        rs.push_str("fn main() { let s = Sample::new(vec![1, 2]); assert_eq!(s.count, 3); assert_eq!(s.values, [1, 2, 9]); }");
        compile_and_run(&rs);
    }
}

#[test]
fn indexed_assignment_keeps_the_receiver_when_only_the_index_reads_self() {
    let rbs = "class Sample\n @index: Integer\n def initialize: (Integer index) -> void\n def update: () -> void\nend";
    let emit = |body: &str| {
        let source = format!("class Sample\n def initialize(index); @index = index; end\n def update; {body}; nil; end\nend");
        let classes = parse_library_with_rbs(source.as_bytes(), rbs, "sample.rb").unwrap();
        rust::emit_library_classes(&classes).unwrap()
    };
    // Compound array writes still lack a usize conversion. Pin the receiver
    // independently and execute the same index read on a supported hash write.
    let rs = emit("values = [0]; values.push(0); values[@index] += 1");
    assert!(rs.contains("pub fn update(&self)"), "{rs}");
    let mut rs = emit("values = {0 => 1}; values[@index] = 9");
    rs.push_str("fn main() { Sample::new(0).update(); }");
    compile_and_run(&rs);
}

#[test]
fn parameter_rebindings_do_not_hide_initial_field_stores() {
    let source = br#"
class Counter
  def initialize(owner, count, delta)
    @owner = owner
    @count = count
    advance
    count += 1
    delta = 2 if delta == 0
    @snapshot = count + delta
  end

  def advance
    @count += 10
    nil
  end
end
"#;
    let rbs = r#"
class Counter[T]
  @owner: T
  @count: Integer
  @snapshot: Integer
  def initialize: (T owner, Integer count, Integer delta) -> void
  def advance: () -> void
end
"#;
    let classes = parse_library_with_rbs(source, rbs, "counter.rb").unwrap();
    let mut rs = rust::emit_library_classes(&classes).unwrap();
    rs.push_str(
        r#"
#[derive(Clone)]
struct Owner(i64);
fn main() {
    let counter = Counter::new(Owner(7), 5, 0);
    assert_eq!((counter.owner.0, counter.count, counter.snapshot), (7, 15, 8));
    let counter = Counter::new(Owner(9), 5, 4);
    assert_eq!((counter.owner.0, counter.count, counter.snapshot), (9, 15, 10));
}
"#,
    );
    compile_and_run(&rs);

    // A helper call before the store must still prevent hoisting it.
    let late = String::from_utf8_lossy(source).replace("@owner = owner", "advance; @owner = owner");
    let classes = parse_library_with_rbs(late.as_bytes(), rbs, "counter.rb").unwrap();
    let error = rust::emit_library_classes(&classes).unwrap_err();
    assert!(error.contains("@owner needs an initial value"), "{error}");
}

fn compile_and_run(rs: &str) {
    let dir = scratch::dir("rust-initializer-helpers");
    std::fs::write(dir.join("main.rs"), rs).unwrap();
    let output = Command::new("rustc")
        .current_dir(&dir)
        .args(["--edition=2024", "main.rs", "-o", "probe"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{rs}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(Command::new(dir.join("probe")).status().unwrap().success());
}
