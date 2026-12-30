fn kotlin_generic_truth_and_writes() -> String {
    let classes = parse_library_with_rbs(
        br#"
class Box
  def initialize(item); @item = item; end
  def both(x, y); x && y; end
  def inverse(x); !x; end
  def predicate(x, active); (x && active) ? 1 : 0; end
  def choose(value); value ? 1 : 0; end
  def pick(value, fallback); value || fallback; end
  def maybe(value); value; end
  def put(value); @item = value; end
end
class Defaults
  def initialize(item, others = []); @item = item; @others = others; end
  def read; @others; end
  def pick(first: {}, last:); last; end
end
class Sink
  def initialize(box); consume(box); end
  def consume(box); box.put(42); end
end
class Base
  def consume(box); box.put(42); end
end
class Child < Base
  def self.consume(box); box; end
  def forward_number(box); consume(box); end
end
class Caller
  def self.route(box); Consumer.forward(box); end
  def self.inherited(child, box); child.consume(box); end
end
class Writer
  def initialize(x); @x = x; end
  def write(box, x); box.put(x); end
end
class Consumer
  def self.forward(box); run(box); end
  def self.via(writer, box); writer.write(box, 42); end
  def self.nullable(box); box.maybe(42); end
  def self.make(box); Sink.new(box); end
  def self.store(box); box.put({"a" => 42}); end
  def self.kw(box); box.put(a: 42); end
  def self.run(box); box.put(42); end
  def self.pass(box); box; end
end
"#,
        r#"
class Box[T]
  @item: T
  def initialize: (T item) -> void
  def both: (T x, T y) -> T
  def inverse: (T x) -> bool
  def predicate: (T x, bool active) -> Integer
  def choose: (T value) -> Integer
  def pick: (T value, T fallback) -> T
  def maybe: (T? value) -> T?
  def put: (T value) -> void
end
class Defaults[T]
  @item: T
  @others: Array[T]
  def initialize: (T item, ?Array[T] others) -> void
  def read: () -> Array[T]
  def pick: (?first: Hash[String, T], last: T) -> T
end
class Sink
  def initialize: (Box box) -> void
  def consume: (Box box) -> void
end
class Base
  def consume: (Box box) -> void
end
class Child < Base
  def self.consume: (Box box) -> Box
  def forward_number: (Box box) -> void
end
class Caller
  def self.route: (Box box) -> void
  def self.inherited: (Child child, Box box) -> void
end
class Writer[U]
  @x: U
  def initialize: (U x) -> void
  def write: (Box box, U x) -> void
end
class Consumer
  def self.via: (Writer[Integer] writer, Box box) -> void
  def self.forward: (Box box) -> void
  def self.nullable: (Box box) -> untyped
  def self.make: (Box box) -> Sink
  def self.store: (Box box) -> void
  def self.kw: (Box box) -> void
  def self.run: (Box box) -> void
  def self.pass: (Box box) -> Box
end
"#,
        "box.rb",
    ).unwrap();
    let (kt, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        kotlin::emit_library_classes(&classes).unwrap()
    });
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    kt
}

#[test]
fn kotlin_raw_write_constrains_only_the_consumed_parameter() {
    let kt = kotlin_generic_truth_and_writes();
    assert!(kt.contains("fun route(box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun via(writer: Writer<Long>, box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun forward(box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun run(box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun pass(box: Box<*>): Box<*>"), "{kt}");
}

#[test]
fn kotlin_raw_write_follows_constructor_and_inherited_calls() {
    let kt = kotlin_generic_truth_and_writes();
    assert!(kt.contains("class Sink(box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun make(box: Box<in Long>): Sink"), "{kt}");
    assert!(kt.contains("fun forwardNumber(box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun inherited(child: Child, box: Box<in Long>)"), "{kt}");
    assert!(kt.contains("fun consume(box: Box<*>): Box<*>"), "{kt}");
}

#[test]
#[ignore = "requires kotlinc and java"]
fn kotlin_generic_truth_and_writes_run() {
    let dir = scratch::dir("kotlin-generic-truth");
    let mut kt = kotlin_generic_truth_and_writes();
    kt.push_str(r#"
fun main() {
    val box = Box<Any?>(null)
    for (value in listOf(null, false)) {
        check(box.inverse(value))
        check(box.both(value, 7L) == value)
        check(box.predicate(value, true) == 0L)
        check(box.choose(value) == 0L)
        check(box.pick(value, "fallback") == "fallback")
    }
    for (value in listOf(true, 0L, "")) {
        check(!box.inverse(value))
        check(box.both(value, 7L) == 7L)
        check(box.predicate(value, true) == 1L)
        check(box.choose(value) == 1L)
        check(box.pick(value, "fallback") == value)
    }
    check(Box(false).pick(false, true))
    check(Defaults(1L).read().isEmpty())
    check(Defaults(1L).pick(last = 7L) == 7L)
    val map = Box(mutableMapOf("a" to 0L))
    Consumer.store(map)
    check(map.item["a"] == 42L)
    map.item.clear()
    Consumer.kw(map)
    check(map.item["a"] == 42L)
    val sink = Box(1L)
    Consumer.make(sink)
    check(sink.item == 42L)
    val child = Child()
    val direct = Box(0L)
    child.forwardNumber(direct)
    check(direct.item == 42L)
    val indirect = Box<Any?>(null)
    Caller.inherited(child, indirect)
    check(indirect.item == 42L)
    check(Child.consume(Box("ok")).item == "ok")
    val numbers = Box(1L)
    check(Consumer.nullable(numbers) == 42L)
    Caller.route(numbers)
    val forwarded = Box(0L)
    Consumer.via(Writer(1L), forwarded)
    check(forwarded.item == 42L)
    check(numbers.item == 42L)
    Consumer.run(box)
    check(box.item == 42L)
    check(Consumer.pass(Box("ok")).item == "ok")
}
"#);
    std::fs::write(dir.join("Main.kt"), kt).unwrap();
    run(Command::new("kotlinc").current_dir(&dir).args([
        "Main.kt", "-include-runtime", "-d", "probe.jar",
    ]));
    run(Command::new("java").current_dir(&dir).args(["-jar", "probe.jar"]));
}
