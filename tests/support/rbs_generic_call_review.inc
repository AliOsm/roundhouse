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
