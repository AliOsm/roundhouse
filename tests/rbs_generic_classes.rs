//! Exercise the same RBS + Ruby library path used for framework runtime files.
use roundhouse::emit::{kotlin, rust};
use roundhouse::rbs::{parse_app_ivars, parse_app_signatures, print_method_signature, print_ty};
use roundhouse::runtime_src::parse_library_with_rbs;
use roundhouse::{ClassId, Symbol, Ty};
use std::process::Command;

#[path = "support/scratch.rs"]
mod scratch;

const SOURCE: &[u8] = br#"
class Box
  def initialize(item)
    @value = item
  end

  def self.number
    new(42)
  end

  def self.text
    self.new("ok")
  end

  def self.default_value
    new(42).value
  end

  def get_value
    @value
  end

  def read
    value
  end

  def value
    @value
  end
end

class Consumer
  def self.number
    Box.new(42).value
  end

  def self.mapping
    Box.new({"a" => "b"}).value
  end

  def self.labels
    Box.new(["left", "right"]).value
  end

  def self.optional_numbers
    Box.new([1, nil]).value
  end

  def self.text
    Box.new("hello").value
  end

  def self.nil_slot(pair); Box.new(pair[1]); end
  def self.past_end(pair); Box.new(pair[2]); end
  def self.optional_slot(pair); Box.new(pair[1]); end
  def self.optional_miss(pair); Box.new(pair[2]); end
  def self.saved_nil(pair); x = pair[2]; x.nil?; end
  def self.boxed_nil(pair); Box.new(pair[2]).value.nil?; end

  def self.article(article)
    Box.new(article).value
  end
end
"#;

const SIG: &str = r#"
class Box[T]
  @value: T
  def initialize: (T item) -> void
  def self.number: () -> Box[Integer]
  def self.text: () -> Box[String]
  def self.default_value: () -> Integer
  def get_value: () -> T
  def read: () -> T
  def value: () -> T
end

class Consumer
  def self.number: () -> Integer
  def self.mapping: () -> Hash[String, String]
  def self.labels: () -> Array[String]
  def self.optional_numbers: () -> Array[Integer?]
  def self.text: () -> String
  def self.nil_slot: ([Integer, nil] pair) -> Box[nil]
  def self.past_end: ([Integer, Integer] pair) -> Box[nil]
  def self.optional_slot: ([Integer, nil] pair) -> Box[Integer?]
  def self.optional_miss: ([Integer, Integer] pair) -> Box[Integer?]
  def self.saved_nil: ([Integer, Integer] pair) -> bool
  def self.boxed_nil: ([Integer, Integer] pair) -> bool
  def self.article: (Article article) -> Article
end
"#;

#[test]
fn scoped_class_parameters_survive_rbs() {
    let source = r#"
class Pair[A, B]
  @second: B
  def swap: () -> Pair[B, A]
  def nested: () -> Hash[String, Array[A]]
  def shadow: [A] (A other) -> A
end
"#;
    let id = ClassId(Symbol::from("Pair"));
    let methods = &parse_app_signatures(source).unwrap()[&id];
    let receiver = Ty::Class {
        id: id.clone(),
        args: vec![Ty::Int, Ty::Str].into(),
    };
    let sig = |name: &str| {
        print_method_signature(name, &methods[&Symbol::from(name)].subst_self(&receiver)).unwrap()
    };
    let ivars = parse_app_ivars(source).unwrap();
    let raw = Ty::Class {
        id: id.clone(),
        args: vec![].into(),
    };
    assert_eq!(
        ivars[&id][&Symbol::from("second")].subst_self(&raw),
        Ty::Untyped
    );
    assert_eq!(sig("swap"), "def swap: () -> Pair[String, Integer]");
    assert_eq!(
        sig("nested"),
        "def nested: () -> Hash[String, Array[Integer]]"
    );
    assert_eq!(sig("shadow"), "def shadow: (untyped other) -> untyped");
    assert_eq!(
        ivars[&id][&Symbol::from("second")].subst_self(&receiver),
        Ty::Str
    );
}

#[test]
fn lexical_class_receiver_and_generic_instance_share_a_library_body() {
    let source = br#"
module Catalog
  class Box
    def initialize(item); @item = item; end
    def self.label; "box"; end
    def label; Box.label; end
    def value; @item; end
  end
end
class Box
  def self.label; 42; end
end
"#;
    let sig = r#"
module Catalog
  class Box[T]
    def initialize: (T item) -> void
    def self.label: () -> String
    def label: () -> String
    def value: () -> T
  end
end
class Box
  def self.label: () -> Integer
end
"#;
    let classes = parse_library_with_rbs(source, sig, "catalog.rb").unwrap();
    let nested = classes
        .iter()
        .find(|c| c.name.0.as_str() == "Catalog::Box")
        .unwrap();
    let instance_body = |name| {
        let method = nested
            .methods()
            .find(|m| {
                m.receiver == roundhouse::dialect::MethodReceiver::Instance
                    && m.name.as_str() == name
            })
            .unwrap();
        method.body.ty.as_ref().unwrap()
    };
    assert_eq!(instance_body("label"), &Ty::Str);
    assert!(
        matches!(instance_body("value"), Ty::TypeParam { binder, .. } if binder.owner == nested.name)
    );
}

#[test]
fn constructor_infers_independent_arguments() {
    let classes = parse_library_with_rbs(SOURCE, SIG, "box.rb").unwrap();
    for method in classes[1].methods() {
        let expected = match method.name.as_str() {
            "number" => "Integer",
            "text" => "String",
            "labels" => "Array[String]",
            "mapping" => "Hash[String, String]",
            "optional_numbers" => "Array[Integer?]",
            "article" => "Article",
            "saved_nil" | "boxed_nil" => {
                assert_eq!(method.body.ty, Some(Ty::Bool));
                continue;
            }
            "nil_slot" | "past_end" | "optional_slot" | "optional_miss" => {
                assert_eq!(print_ty(method.body.ty.as_ref().unwrap()), "Box[nil]");
                continue;
            }
            _ => unreachable!(),
        };
        let roundhouse::expr::ExprNode::Send {
            recv: Some(recv), ..
        } = method.body.node.as_ref()
        else {
            panic!("expected value read")
        };
        assert_eq!(
            print_ty(recv.ty.as_ref().unwrap()),
            format!("Box[{expected}]")
        );
        assert_eq!(print_ty(method.body.ty.as_ref().unwrap()), expected);
    }
}

fn generated() -> (String, String) {
    let mut classes = parse_library_with_rbs(SOURCE, SIG, "box.rb").unwrap();
    classes.extend(parse_library_with_rbs(
        b"class NamedParams\n def initialize(a, b); @a=a; @b=b; end\n def first; @a; end\n def second; @b; end\n def count; 1; end\nend",
        "class NamedParams[Clone, Long]\n def initialize: (Clone a, Long b) -> void\n def first: () -> Clone\n def second: () -> Long\n def count: () -> Integer\nend",
        "named_params.rb",
    ).unwrap());
    for (name, params, key) in [("Store", "K,V", "K"), ("Labels", "V", "String")] {
        classes.extend(
            parse_library_with_rbs(
                format!(
                    r#"
class {name}
  def initialize(h); @h=h; end
  def read(k); @h[k]; end
  def again(k); read(k); end
  def maybe(k); @h[k]; end
  def explicit(k); return @h[k]; end
  def indirect(k); found = @h[k]; found; end
  def prefixed(k); other = k; found = @h[other]; found; end
  def keep(k, fallback); found = @h[k]; fallback; end
  def nullable(value); {{"key" => value}}; end
  def plain(value); {{"key" => value}}; end
  def accept(h); h; end
  def empty; accept({{}}); end
  def guard(k, flag); return @h[k] if flag; @h[k]; end
  def choose(k, other, flag)
    if flag
      @h[k]
    else
      n = other
      @h[n]
    end
  end
  def optional(k); return @h[k]; end
end
"#
                )
                .as_bytes(),
                &format!(
                    r#"
class {name}[{params}]
  def initialize: (Hash[{key},V] h) -> void
  def read: ({key} k) -> V
  def again: ({key} k) -> V
  def maybe: ({key} k) -> V?
  def explicit: ({key} k) -> V
  def indirect: ({key} k) -> V
  def prefixed: ({key} k) -> V
  def keep: ({key} k, V fallback) -> V
  def nullable: (V value) -> Hash[String, V?]
  def plain: (V value) -> Hash[String, V]
  def accept: (Hash[{key},V] h) -> Hash[{key},V]
  def empty: () -> Hash[{key},V]
  def guard: ({key} k, bool flag) -> V
  def choose: ({key} k, {key} other, bool flag) -> V
  def optional: ({key} k) -> V?
end
"#
                ),
                "store.rb",
            )
            .unwrap(),
        );
    }
    classes.extend(
        parse_library_with_rbs(
            br#"
class OptionalTuple
  def initialize(item); @item=item; end
  def item; @item; end
end
class TripleRead
  def absent; @item[-4].nil?; end
  def initialize(item); @item=item; @count=0; end
  def step; @count=@count+1; @count; end
  def read; @item[step]; end
  def at(i); @item[i]; end
  def missing; return @item[3]; end
  def discard; @item[step]; end
end
class NilPair
  def value; @item[1]; end
  def empty; @item[1].nil?; end
  def initialize(item); @item=item; end
  def item; @item; end
end
class GuardedTuple
  def initialize; @pair=nil; end
  def put(pair); @pair=pair; end
  def first
    return nil if @pair.nil?
    @pair[0]
  end
end
class SingleTuple
  def initialize(item); @item=item; end
  def first; @item[0]; end
end
class WideTuple
  def initialize(item); @item=item; end
  def first; @item[0]; end
end
class TupleBox
  def initialize(item); @item=item; end
  def first; @item[0]; end
  def item; @item; end
end
class NestedTuple
  def initialize(item); @item=item; end
  def item; @item; end
end
class TupleUser
  def self.pick_pair(text, a, b); OptionalTuple.new(text ? a : b); end
  def self.sequence_pair(flag)
    OptionalTuple.new(if flag; n=42; [n,"x"]; else; n=7; [n,"y"]; end)
  end
  def self.optional_pair(flag); OptionalTuple.new(flag ? [42,"x"] : nil); end
  def self.nil_pair; NilPair.new([42,nil]); end
  def self.single; SingleTuple.new([42]).first; end
  def self.wide; WideTuple.new([42,"x","b","z"]).first; end
  def self.pair; TupleBox.new([42,"x"]); end
  def self.assigned; TupleBox.new((n = 42; [n, "x"])); end
  def self.triple; NestedTuple.new(["a",["b",42],"c"]); end
end
class Slots
  def second_size(a,b); b.length; end
  def mutate_argument(s,t)
    s = t
    n = second_size(s, if s.empty?; s << "a"; "x"; else; "y"; end)
    n + s.length
  end
  def text_size(s); s.length; end
  def borrowed_sizes(s,t,flag,n,opt)
    s = t
    total = 0
    while n > 0
      s << "a"
      total += text_size(opt || s)
      total += text_size(flag ? s : "x")
      total += text_size(case flag; when true; s; else; "x"; end)
      n -= 1
    end
    total
  end
  def copy_sizes(s,t,n)
    size=0
    while n > 0
      if n == 1; s=t; end
      copy=s
      size += copy.length
      n -= 1
    end
    size
  end
  def initialize(x); @x=x; @items=[x]; @labels={"x"=>x}; @marker=0; end
  def marker; @marker; end
  def loop_choice(x,y,flag)
    while flag
      x=y
      flag=false
    end
    x
  end
  def temporary(x,flag)
    if flag; x=0; x+=1; @marker=x; end
    @x
  end
  def repeat_choice(x,y,n)
    while n > 0
      n -= 1
      x=y
    end
    x
  end
  def decrement(x,n); n -= 1; n; end
  def step(n); n -= 1; n; end
  def reset_step(n,flag)
    n=0.0
    if flag; n=2.0; end
    n -= 1
    n
  end
  def suffix(x,s); s += "x"; s; end
  def copy_suffix(x,s,t); s = t; s += "x"; s; end
  def change_count(n,other); n=other; return 0 if n.nil?; n+=1; n; end
  def shift_count(n,other,flag)
    return nil if n.nil?
    n = n + 1
    if flag; n = other; end
    n
  end
  def twice(n,other,x)
    n = other
    return 0 if n.nil?
    saved = n
    n = x
    return saved if n.nil?
    n += 1
    n
  end
  def replace_present(n,other)
    return 0 if n.nil?
    n = other
    n.nil? ? 0 : n
  end
  def delayed_guard(n,other)
    n = other
    fallback = 0
    return fallback if n.nil?
    n = n + 1
    n
  end
  def change_counter(n,other)
    n = other
    return 0.0 if n.nil?
    while n > 0.0
      n -= 1
    end
    n
  end
  def replace_count(n,other)
    fallback = n
    n = other
    return fallback if n.nil?
    n += 1
    n
  end
  def increment_present(x,n); return 0 if n.nil?; n += 1; n; end
  def decrement_present(n)
    if n.nil?; nil; else; n -= 1; end
    n
  end
  def guarded_step(n); return 0.0 if n.nil?; n -= 1; n; end
  def guarded_countdown(n,once)
    return 0.0 if n.nil?
    if once
      n -= 1
    else
      while n > 0.0
        n -= 1
      end
    end
    n
  end
  def guarded_choice(x,y,n)
    return x if n.nil?
    while n > 0.0
      n -= 1
      x = y
    end
    x
  end
  def select_length(x,s,t,flag)
    if x.nil?; s = flag ? s : t; end
    s.length
  end
  def after_reset(x,n,other)
    n = n.nil? ? 0 : n
    if x.nil?; n = other; end
    n
  end
  def float_choice(x,y,n)
    while n > 0.0
      n -= 1
      x=y
    end
    x
  end
  def case_choice(x,y,z,flag)
    case flag
    when true then x=y
    else x=z
    end
    x
  end
  def rescue_choice(x,y,z,flag)
    begin
      x=y if flag
    rescue
      x=z
    end
    x
  end
  def nested_choice(x,y,outer,inner)
    if outer
      if inner; x=y; @marker=9; end
      [x]
    else
      [x]
    end
  end
  def choose(x,y,flag)
    if flag
      x=y
      @marker=9
    end
    [x]
  end
  def branch_values(x,y,z,flag)
    if flag; x=y; else; x=z; end
    @marker=9
    items=[x]
    items
  end
  def items; @items; end
  def labels; @labels; end
  def copies(v); {"a"=>v, "b"=>v}; end
  def values; [@x]; end
  def accept(xs); xs; end
  def via_local; items = [@x]; accept(items); end
  def single; @x; end
  def count; self.class.count; end
  def self.count; 42; end
end
class Table
  def initialize(h); @h=h; end
  def read(k); @h[k]; end
  def wrap(x); Slots.new(x); end
  def self.unwrap(t); t.wrap(42).single; end
  def self.fetch(k); Table.new({"a"=>42,"b"=>nil}).read(k); end
  def missing(x); x.nil?; end
  def self.absent(k)
    t = Table.new({"a"=>42,"b"=>nil})
    t.missing(t.read(k))
  end
  def self.reboxed(k); Slots.new(Table.new({"a"=>42,"b"=>nil}).read(k)).single; end
end
class StoredSlots
  def initialize(slots); @items=slots.items; @labels=slots.labels; end
end
class GuardedSlot
  def initialize; @x=nil; end
  def relay(x,y); x=y; return if x.nil?; @x=x; end
  def guarded(x,y); return if y.nil?; x=y; return if x.nil?; @x=x; end
  def missing; @x.nil?; end
end
class ForwardBox
  def self.wrap(t, k); ForwardBox.new(t.read(k)); end
  def self.read_or(k); ForwardBox.new(Table.new({"a"=>42,"b"=>nil}).read(k)).or_else(0); end
  def or_else(d); @x.nil? ? d : @x; end
  def put(v); @x=v; end
  def put_present(v); return if v.nil?; @x=v; end
  def put_branch(v, other); if v.nil?; v=other; else; @x=v; end; v; end
  def self.make(item); new(item); end
  def initialize(x); @x=x; end
  def value; @x; end
end
class NestedReader
  def initialize(labels); @labels=labels; end
  def fetch; @labels.read("key"); end
end
class WrappedBox
  def initialize(box); @box=box; end
  def box; @box; end
end
class UseBox
  def self.forward(opt); ForwardBox.new(opt).value; end
  def self.wrapped; WrappedBox.new(ForwardBox.new(42)).box.value; end
end
"#,
            r#"
class OptionalTuple[T]
  def initialize: ([T, String]? item) -> void
  def item: () -> [T, String]?
end
class TripleRead[T]
  def absent: () -> bool
  def step: () -> Integer
  def read: () -> T?
  def initialize: ([T, T, T] item) -> void
  def at: (Integer i) -> T?
  def missing: () -> T?
  def discard: () -> void
end
class NilPair[T]
  def value: () -> T?
  def empty: () -> bool
  def initialize: ([T, nil] item) -> void
  def item: () -> [T, nil]
end
class GuardedTuple[T]
  @pair: [T, String]?
  def initialize: () -> void
  def put: ([T, String] pair) -> void
  def first: () -> T?
end
class SingleTuple[T]
  def initialize: ([T] item) -> void
  def first: () -> T
end
class WideTuple[T]
  def initialize: ([T, String, String, String] item) -> void
  def first: () -> T
end
class TupleBox[T]
  def first: () -> T
  def initialize: ([T, String] item) -> void
  def item: () -> [T, String]
end
class NestedTuple[T]
  def initialize: ([String, [T, Integer], String] item) -> void
  def item: () -> [String, [T, Integer], String]
end
class TupleUser
  def self.pick_pair: (String? text, [Integer, String] a, [Integer, String] b) -> OptionalTuple[Integer]
  def self.sequence_pair: (bool flag) -> OptionalTuple[Integer]
  def self.optional_pair: (bool flag) -> OptionalTuple[Integer]
  def self.nil_pair: () -> NilPair[Integer]
  def self.single: () -> Integer
  def self.wide: () -> Integer
  def self.pair: () -> TupleBox[Integer]
  def self.assigned: () -> TupleBox[Integer]
  def self.triple: () -> NestedTuple[String]
end
class Slots[T]
  def second_size: (String a, String b) -> Integer
  def mutate_argument: (String s, String t) -> Integer
  def text_size: (String s) -> Integer
  def borrowed_sizes: (String s, String t, bool flag, Integer n, String? opt) -> Integer
  def copy_sizes: (String s, String t, Integer n) -> Integer
  @items: Array[T?]
  @labels: Hash[String,T?]
  def initialize: (T x) -> void
  def items: () -> Array[T?]
  def marker: () -> Integer
  def loop_choice: (T x, T y, bool flag) -> T
  def temporary: (T x, bool flag) -> T
  def repeat_choice: (T x, T y, Integer n) -> T
  def decrement: (T x, Float n) -> Float
  def step: (Float n) -> Float
  def reset_step: (Float? n, bool flag) -> Float
  def suffix: (T x, String s) -> String
  def copy_suffix: (T x, String s, String t) -> String
  def change_count: (Float? n, Integer? other) -> Integer
  def shift_count: (Integer? n, Integer? other, bool flag) -> Integer?
  def twice: (Integer? n, Integer? other, Integer? x) -> Integer
  def replace_present: (Integer? n, Integer? other) -> Integer
  def delayed_guard: (Integer? n, Integer? other) -> Integer
  def change_counter: (Integer? n, Float? other) -> Float
  def replace_count: (Integer n, Integer? other) -> Integer
  def increment_present: (T x, Integer? n) -> Integer
  def decrement_present: (Float? n) -> Float?
  def guarded_step: (Float? n) -> Float
  def guarded_countdown: (Float? n, bool once) -> Float
  def guarded_choice: (T x, T y, Float? n) -> T
  def select_length: (T? x, String s, String t, bool flag) -> Integer
  def after_reset: (T? x, Integer? n, Integer? other) -> Integer?
  def float_choice: (T x, T y, Float n) -> T
  def case_choice: (T x, T y, T z, bool flag) -> T
  def rescue_choice: (T x, T y, T z, bool flag) -> T
  def nested_choice: (T x, T y, bool outer, bool inner) -> Array[T]
  def choose: (T x, T y, bool flag) -> Array[T]
  def branch_values: (T x, T y, T z, bool flag) -> Array[T]
  def labels: () -> Hash[String,T?]
  def copies: (T v) -> Hash[String,T]
  def values: () -> Array[T]
  def accept: (Array[T] xs) -> Array[T]
  def via_local: () -> Array[T]
  def single: () -> T
  def count: () -> Integer
  def self.count: () -> Integer
end
class Table[V]
  def initialize: (Hash[String,V] h) -> void
  def read: (String k) -> V?
  def wrap: (V? x) -> Slots[V?]
  def self.unwrap: (Table[Integer?] t) -> Integer?
  def self.fetch: (String k) -> Integer?
  def missing: (V? x) -> bool
  def self.absent: (String k) -> bool
  def self.reboxed: (String k) -> Integer?
end
class StoredSlots
  def initialize: (Slots[Integer?] slots) -> void
end
class GuardedSlot[T]
  @x: T?
  def initialize: () -> void
  def relay: (T? x, T? y) -> void
  def guarded: (T? x, T? y) -> void
  def missing: () -> bool
end
class ForwardBox[T]
  def self.wrap: (Table[Integer?] t, String k) -> ForwardBox[Integer]
  def self.read_or: (String k) -> Integer
  def or_else: (T d) -> T
  def put: ((T | nil)? v) -> void
  def put_present: (T? v) -> void
  def put_branch: (T? v, T? other) -> T?
  def self.make: (Integer item) -> instance
  def initialize: ((T | nil)? x) -> void
  def value: () -> (T | nil)?
end
class NestedReader[T]
  def initialize: (Labels[Box[T]] labels) -> void
  def fetch: () -> Box[T]
end
class WrappedBox[T]
  def initialize: (ForwardBox[T] box) -> void
  def box: () -> ForwardBox[T]
end
class UseBox
  def self.forward: (Integer? opt) -> Integer?
  def self.wrapped: () -> Integer?
end
"#,
            "forward.rb",
        )
        .unwrap(),
    );
    classes.extend(parse_library_with_rbs(
        br#"
class GenericFlow
  def initialize(item); @item = item; end
  def self.make; ::GenericFlow.new(42); end
  def item; @item; end
  def run(x, y, flag)
    out = [if flag; x = y; x; else; x; end, x]
    out
  end
end
class NullableKeys
  def initialize(x); @items = {x => "value"}; end
  def items; @items; end
end
"#,
        r#"
class GenericFlow[T]
  def initialize: (T item) -> void
  def self.make: () -> instance
  def item: () -> T
  def run: (T x, T y, bool flag) -> Array[T]
end
class NullableKeys[T]
  @items: Hash[T?, String]
  def initialize: (T x) -> void
  def items: () -> Hash[T?, String]
end
"#,
        "flow.rb",
    ).unwrap());
    let rs = rust::emit_library_classes(&classes).unwrap();
    let (kt, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        classes.iter().map(|class| kotlin::emit_library_class_result(class).unwrap()).collect()
    });
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    (rs, kt)
}

#[test]
fn declarations_keep_type_parameters() {
    let (rs, kt) = generated();
    assert!(rs.contains("struct Box<T>"), "{rs}");
    assert!(rs.contains("pub value: T,"), "{rs}");
    assert!(kt.contains("class Box<T>(item: T)"), "{kt}");
    assert!(kt.contains("fun value(): T"), "{kt}");
}

fn run(cmd: &mut Command) {
    let result = cmd.output().unwrap();
    assert!(
        result.status.success(),
        "{cmd:?}\n{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

// Compile the actual app-sidecar declarations and model callers in the
// existing smoke binaries, without pulling in the web server or database.
fn app_calls(target: roundhouse::project::BuildTarget) -> String {
    use roundhouse::project::{BuildTarget, target_files};
    let rust = target == BuildTarget::Rust;
    let dir = scratch::dir(if rust { "rust-calls" } else { "kotlin-calls" });
    for sub in ["lib", "sig", "app/models", "db"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    let mut ruby = String::new();
    let mut rbs = String::new();
    for (name, param, input, output) in [
        ("Named", "item:, label:", "label: String, item: T", "T"),
        ("Names", "item", "Array[T] item", "Array[T]"),
        ("Scores", "item", "Array[T?] item", "Array[T?]"),
        (
            "Ratings",
            "item",
            "Hash[String, T?] item",
            "Hash[String, T?]",
        ),
        (
            "IndexBox",
            "item",
            "Hash[String, T] item",
            "Hash[String, T]",
        ),
        ("Maybe", "item", "T? item", "T?"),
        ("Twin", "item", "T item", "T"),
    ] {
        ruby += &format!(
            "class {name}\n def initialize({param}); @item = item; end\n def item; @item; end\n"
        );
        rbs += &format!(
            "class {name}[T]\n def initialize: ({input}) -> void\n def item: () -> {output}\n"
        );
        if matches!(name, "Ratings" | "IndexBox") {
            ruby += " def lookup(key, fallback); @item[key] || fallback; end\n";
            rbs += " def lookup: (String key, T fallback) -> T\n";
            ruby += " def optional(key, fallback); @item[key] || fallback; end\n";
            rbs += " def optional: (String key, T? fallback) -> T?\n";
            ruby += " def or_nil(key); @item[key] || nil; end\n";
            rbs += " def or_nil: (String key) -> T?\n";
        }
        if name == "IndexBox" {
            ruby += "
 def merge(extra); extra; end
 def read(key); @item[key]; end
 def nested_read(key); @item[key]; end
 def echo(item); item; end
 def self.merge; 7; end
 def self.other; 8; end
 def self.copy_map(extra); extra; end
 def copy_map(extra); extra; end
 def self.from_self; self.copy_map({'answer' => 42}); end
 def self.from_bare; copy_map({'answer' => 17}); end
 def other(extra); extra; end
";
            rbs += "
 def merge: (Hash[String,T] extra) -> Hash[String,T]
 def read: (String key) -> T?
 def nested_read: (String key) -> (T | nil)?
 def echo: (T item) -> T
 def self.merge: () -> Integer
 def self.other: () -> Integer
 def self.copy_map: (Hash[String,Integer] extra) -> Hash[String,Integer]
 def copy_map: (Hash[String,T] extra) -> Hash[String,T]
 def self.from_self: () -> Hash[String,Integer]
 def self.from_bare: () -> Hash[String,Integer]
 def other: (Hash[String,T] extra) -> Hash[String,T]
";
        }
        if name == "Twin" {
            ruby += "
 def self.initialize(label); 7; end
 def nested; {'outer' => {'inner' => @item}}; end
 def nullable_field; return {'key' => @item}; end
 def self.make(label: \"ok\", item:); new(item); end
 def self.item; 7; end
 def answer; 42; end
 def replicate; self.class.new(@item); end
 def self.seed; number = 17; new(number); end
 def self.explicit; return self.new(23); end
 def self.wrap(x); new(x); end
 def add(n); n + 1; end
 def class_item; 9; end
 def empty?; false; end
 def self.empty?; true; end
";
            rbs += "
 def self.initialize: (String label) -> Integer
 def nested: () -> Hash[String, Hash[String,T]]
 def nullable_field: () -> Hash[String,T?]
 def self.make: (item: Integer, ?label: String) -> instance
 def self.item: () -> Integer
 def answer: () -> Integer
 def replicate: () -> Twin[T]
 def self.seed: () -> instance
 def self.explicit: () -> instance
 def self.wrap: (Integer x) -> instance
 def add: (Integer n) -> Integer
 def class_item: () -> Integer
 def empty?: () -> bool
 def self.empty?: () -> bool
";
        }
        ruby += "end\n";
        rbs += "end\n";
    }
    ruby += "class Lookup\n def initialize; end\n def echo(k); k; end\n def self.run; Lookup.new.echo(42); end\n def self.bare; new.echo(43); end\nend\n";
    rbs += "class Lookup[T]\n def initialize: () -> void\n def echo: (T k) -> T\n def self.run: () -> untyped\n def self.bare: () -> untyped\nend\n";
    ruby += "class Tagged\n def initialize(label: 'ok', code:); @label=label; @code=code; end\n def echo(k); k; end\n def self.run; Tagged.new(code: 1).echo(42); end\n def self.bare; new(code: 1).echo(43); end\nend\n";
    rbs += "class Tagged[T]\n def initialize: (code: Integer, ?label: String) -> void\n def echo: (T k) -> T\n def self.run: () -> untyped\n def self.bare: () -> untyped\nend\n";
    ruby += "class Bag\n def initialize(seed); @seed=seed; @items=[nil]; @map={'x'=>nil}; end\n def items; @items; end\n def map; @map; end\nend\n";
    rbs += "class Bag[T]\n @items: Array[T?]\n @map: Hash[String,T?]\n def initialize: (T seed) -> void\n def items: () -> Array[T?]\n def map: () -> Hash[String,T?]\nend\n";
    ruby += "class Coupled\n def initialize(items, right); @items = items; @right = right; end\n def items; @items; end\nend\n";
    rbs += "class Coupled[T]\n def initialize: (Array[T?] items, T right) -> void\n def items: () -> Array[T?]\nend\n";
    ruby += "class PairedMap\n def initialize(items:, right:); @items = items; @right = right; end\n def items; @items; end\nend\n";
    rbs += "class PairedMap[T]\n def initialize: (right: T, items: Hash[String,T?]) -> void\n def items: () -> Hash[String,T?]\nend\n";
    ruby += r#"
class NullableResult
  def initialize(item); @item = item; end
  def value; @item; end
  def items; [@item, nil]; end
  def labels; {"key" => @item}; end
  def self.list(x); b = NullableResult.new(x); b.items; end
  def self.map_values(x); NullableResult.new(x).labels; end
  def self.choose(flag); NullableResult.new(flag ? 42 : nil).value; end
  def self.reverse(flag); NullableResult.new(flag ? nil : "ok").value; end
  def self.pass(x); x; end
  def self.forward(flag); NullableResult.pass(flag ? 42 : nil); end
  def self.branch(a,b); NullableResult.pass(if a then 42 elsif b then 2 end); end
  def self.pick(flag); NullableResult.pass(case flag when true then 42 else nil end); end
  def self.select_value(flag); NullableResult.new(case flag when true then 42 else nil end).value; end
end
"#;
    rbs += r#"
class NullableResult[T]
  def initialize: (T item) -> void
  def value: () -> T
  def items: () -> Array[T?]
  def labels: () -> Hash[String, T?]
  def self.list: (Integer? x) -> Array[Integer?]
  def self.map_values: (Integer? x) -> Hash[String, Integer?]
  def self.choose: (bool flag) -> Integer?
  def self.reverse: (bool flag) -> String?
  def self.pass: (Integer? x) -> Integer?
  def self.forward: (bool flag) -> Integer?
  def self.branch: (bool a, bool b) -> Integer?
  def self.pick: (bool flag) -> Integer?
  def self.select_value: (bool flag) -> Integer?
end
"#;
    std::fs::write(dir.join("lib/boxes.rb"), ruby).unwrap();
    std::fs::write(dir.join("sig/boxes.rbs"), rbs).unwrap();
    std::fs::write(dir.join("db/schema.rb"), "ActiveRecord::Schema.define do\n create_table :articles do |t|\n t.string :title\n end\nend\n").unwrap();
    std::fs::write(
        dir.join("app/models/article.rb"),
        r#"
class Article < ActiveRecord::Base
  def self.probe_factory; Twin.make(item: 42).item; end
  def self.probe_nested_read; IndexBox.new({"a" => 42}).nested_read("a"); end
  def self.probe_nested_optional; IndexBox.new({"a" => 42, "b" => nil}).nested_read("b"); end
  def self.probe_direct_read; IndexBox.new({"a" => 42, "b" => nil}).read("a"); end
  def self.probe_read_list; [IndexBox.new({"a" => 42, "b" => nil}).read("a")]; end
  def self.probe_local_read
    table = IndexBox.new({"a" => 42, "b" => nil})
    value = table.read("b")
    value
  end
  def self.probe_nullable; IndexBox.new({"a" => 1, "b" => nil}).echo(nil); end
  def self.probe_nullable_merge; IndexBox.new({"a" => 1, "b" => nil}).merge({"c" => 2}); end
  def self.probe_string_echo; IndexBox.new({"a" => "x"}).echo("ok"); end
  def self.probe_nil_key; Twin.new({nil => 1}).item; end
  def self.probe_nested_nil; Twin.new({"x" => [nil]}).item; end
  def self.probe_paired; Coupled.new([nil], 42).items; end
  def self.probe_empty_items; Coupled.new([], 42).items; end
  def self.probe_empty_entries; PairedMap.new(right: 42, items: {}).items; end
  def self.probe_paired_map; PairedMap.new(items: {"x" => nil}, right: 42).items; end
  def self.probe_nils; Twin.new([nil]).item; end
  def self.probe_nil_map; Twin.new({"x" => nil}).item; end
  def self.probe_wrapped; Twin.wrap(17).item; end
  def self.probe_add; Twin.new(1).add(3); end
  def self.probe_self; IndexBox.from_self; end
  def self.probe_bare; IndexBox.from_bare; end
  def self.probe_other; IndexBox.new({"a" => 1}).other({"b" => 2}); end
  def self.probe_singleton; IndexBox.other; end
  def self.probe_merge; IndexBox.new({"a" => 1}).merge({"b" => 2}); end
  def self.probe_predicate; Twin.empty?; end
  def self.probe_copy; Twin.new("test").replicate.item; end
  def self.probe_explicit; Twin.explicit.item; end
  def self.probe_seed; Twin.seed.item; end
  def self.probe_keyword; Named.new(label: "id", item: 42).item; end
  def self.probe_named_map; Named.new(item: {answer: 42}, label: "id").item; end
  def self.probe_records; Twin.new([{answer: 42}]).item; end
  def self.probe_options; Twin.new(answer: 42).item; end
  def self.probe_nested; Twin.new({"outer" => {"inner" => 1}}).item; end
  def self.probe_missing; IndexBox.new({"a" => 1, "b" => nil}).item; end
  def self.probe_strings; Ratings.new({"a" => "x"}).item; end
  def self.probe_ratings; Ratings.new({"a" => 1}).item; end
  def self.probe_full; Scores.new([1]).item; end
  def self.probe_scores; Scores.new([1, nil]).item; end
  def self.probe_array; Names.new(["a", "b"]).item; end
  def self.probe_map; IndexBox.new({"a" => "x"}).item; end
  def self.probe_optional; Maybe.new(42).item; end
  def self.probe_nil; Twin.new(nil).item; end
  def self.probe_answer; Twin.new(42).answer; end
  def self.probe_instance; Twin.new("ok").item; end
  def self.probe_class; Twin.item; end
end
"#,
    )
    .unwrap();
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let (files, diagnostics) =
        roundhouse::emit::diagnostics::scope(|| target_files(&app, &dir, target).unwrap());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let mut code = String::new();
    let mut untyped = Vec::new();
    for (path, body) in files {
        if path.ends_with("/article.rs") || path.ends_with("/Article.kt") {
            let (start, end) = if rust {
                ("pub fn probe_", "\n    }")
            } else {
                ("fun probe", "\n        }")
            };
            for method in body.split(start).skip(1) {
                code += start;
                code += method.split_once(end).unwrap().0;
                code += "\n}\n";
            }
        } else if path.contains("/models/")
            && [
                "Named",
                "Names",
                "Scores",
                "Ratings",
                "IndexBox",
                "Maybe",
                "Twin",
                "Bag",
                "Lookup",
                "Tagged",
                "Coupled",
                "PairedMap",
                "NullableResult",
            ]
            .iter()
            .any(|name| body.contains(&format!(" {name}<T>")))
        {
            let start = if rust {
                "#[derive(Clone, Default)]"
            } else {
                "open class "
            };
            let class = &body[body.find(start).unwrap()..];
            if rust && (class.contains("struct Lookup<T>") || class.contains("struct Tagged<T>")) {
                untyped.push(class.trim().to_owned());
            } else {
                code += class;
                code += "\n";
            }
        }
    }
    if rust {
        untyped.sort();
        assert_eq!(untyped.join("\n\n"), include_str!("support/rbs_generic_untyped.inc").trim());
    }
    code
}

// CI runs a nextest archive without a Cargo registry. Compile the two
// serde_json callers with this test, then compare their complete source
// with current emission above. The other classes only need rustc.
mod untyped {
    include!("support/rbs_generic_untyped.inc");
}

#[test]
fn kotlin_app_emits_typed_constructors_without_a_jvm() {
    let code = app_calls(roundhouse::project::BuildTarget::Kotlin);
    assert!(code.contains("Lookup<Any?>().echo(42L)"), "{code}");
    assert!(code.contains("Lookup<Any?>().echo(43L)"), "{code}");
    assert!(code.contains(r#"Tagged<Any?>(code = 1L).echo(42L)"#), "{code}");
    assert!(code.contains(r#"Tagged<Any?>(code = 1L).echo(43L)"#), "{code}");
    assert!(code.contains("fun probeFactory(): Long"), "{code}");
}

#[test]
fn rust_box_runs() {
    let dir = scratch::dir("rust-box");
    let (mut rs, _) = generated();
    let nested = parse_library_with_rbs(
        br#"
class NullableRows
  def initialize(items); @items=items; end
end
class Selector
  def choose(flag,xs,ys); NullableRows.new(flag ? xs : ys); end
  def pick(flag,xs,ys); NullableRows.new(case flag when true then xs else ys end); end
  def last(xs); NullableRows.new((saved = xs; saved)); end
end
class OptionalList
  def initialize(items); @items = items; end
  def missing; @items == nil; end
  def present; @items != nil; end
end
class IndexSlot
  def initialize(item); @item = item; end
  def [](key); key; end
  def self.run; IndexSlot.new("seed")["key"]; end
end
"#,
        r#"
class NullableRows[V]
  def initialize: (Array[V?] items) -> void
end
class Selector[T]
  def choose: (bool flag, Array[T] xs, Array[T] ys) -> NullableRows[T]
  def pick: (bool flag, Array[T] xs, Array[T] ys) -> NullableRows[T]
  def last: (Array[T] xs) -> NullableRows[T]
end
class OptionalList[V]
  @items: Array[V]?
  def initialize: (Array[V]? items) -> void
  def missing: () -> bool
  def present: () -> bool
end
class IndexSlot[T]
  def initialize: (T item) -> void
  def []: (T key) -> T
  def self.run: () -> String
end
"#,
        "nested.rb",
    ).unwrap();
    rs.push_str(&rust::emit_library_classes(&nested).unwrap());
    let classes = parse_library_with_rbs(
        b"class Pair\n def initialize(first, ignored, stop)\n @first = first\n return if stop\n end\n def replace(item)\n @first = item\n end\n def first\n @first\n end\nend",
        "class Pair[A, B]\n def initialize: (A first, B ignored, bool stop) -> void\n def replace: (A item) -> void\n def first: () -> A\nend",
        "pair.rb",
    ).unwrap();
    rs.push_str(&rust::emit_library_classes(&classes).unwrap());
    let implicit = parse_library_with_rbs(
        b"class LateSlot\n def initialize; end\n def relay(x,y); x=y; return if x.nil?; @x=x; end\n def missing; @x == nil; end\n def choose(d); @x == nil ? d : @x; end\n def present(d); @x != nil ? @x : d; end\nend",
        "class LateSlot[T]\n @x: T?\n def initialize: () -> void\n def relay: (T? x, T? y) -> void\n def missing: () -> bool\n def choose: (T d) -> T\n def present: (T d) -> T\nend",
        "late_slot.rb",
    ).unwrap();
    rs.push_str(&rust::emit_library_classes(&implicit).unwrap());
    let cache = parse_library_with_rbs(
        b"class Cache\n def initialize(data)\n @data = data\n end\n def fetch_key(key); @data.fetch(key, nil); end\n def fallback(key); @data[key] || 'absent'; end\n def lookup(key)\n @data[key]\n end\nend",
        "class Cache[K]\n def fetch_key: (K key) -> String?\n def initialize: (Hash[K, String] data) -> void\n def fallback: (K key) -> String\n def lookup: (K key) -> String?\nend",
        "cache.rb",
    ).unwrap();
    rs.push_str(&rust::emit_library_classes(&cache).unwrap());
    let lookup = parse_library_with_rbs(
        b"class MapLookup\n def lookup(data, key); data[key]; end\nend",
        "class MapLookup[K]\n def lookup: (Hash[K, String] data, K key) -> String?\nend",
        "lookup.rb",
    )
    .unwrap();
    rs.push_str(&rust::emit_library_classes(&lookup).unwrap());
    let keys = parse_library_with_rbs(
        b"class Keys\n def initialize(key); @key=key; end\n def lookup(map); map[@key]; end\nend",
        "class Keys[K]\n def initialize: (Array[K] key) -> void\n def lookup: (Hash[Array[K],String] map) -> String?\nend",
        "keys.rb",
    ).unwrap();
    rs.push_str(&rust::emit_library_classes(&keys).unwrap());
    let factory = parse_library_with_rbs(
        br#"
class Factory
  def initialize(item, enabled = true)
    @item = item
    @enabled = enabled
  end
  def self.make; self.new(42); end
  def enabled; @enabled; end
  def self.answer; 7; end
  def answer; self.class.answer; end
end
"#,
        r#"
class Factory[T]
  def initialize: (T item, ?bool enabled) -> void
  def self.make: () -> Factory[Integer]
  def enabled: () -> bool
  def self.answer: () -> Integer
  def answer: () -> Integer
end
"#,
        "factory.rb",
    )
    .unwrap();
    rs.push_str(&rust::emit_library_classes(&factory).unwrap());
    let helpers = parse_library_with_rbs(
        br#"
class Shadowed
  def initialize(item); @item=item; end
  def width(n,other)
    fallback = n.nil? ? 0 : n
    n = other
    return fallback if n.nil?
    n = n.to_s
    n.length
  end
end
class NestedIndex
  def initialize(key, payload); @inner=Keyed.new(key); @payload=payload; end
  def read(key); @inner.read(key); end
end
class Keyed
  def initialize(key); @data={key => 1}; end
  def read(key); @data[key]; end
end
class Cleaner
  def initialize(item); @seed = 1; @item = pick(@seed, self.normalize(item)); end
  def pick(seed, item); item; end
  def normalize(item); finish?(item); end
  def __rh_constructor_finish_pred; 12; end
  def finish?(item); item; end
  def item; @item; end
  def foo; 1; end
  def foo_; 2; end
  def class_foo; 3; end
  def self.foo; 4; end
  def self.foo_; 5; end
end
class Legacy
  def initialize; end
end
class Outer
  def initialize(item); @item = item; end
end
class Deferred
  def initialize(seed); @seed = seed; end
  def store(item); @item = item; end
end
"#,
        r#"
class Shadowed[T]
  def initialize: (T item) -> void
  def width: (Integer? n, Integer? other) -> Integer
end
class NestedIndex[K,V]
  def initialize: (K key, V payload) -> void
  def read: (K key) -> Integer?
end
class Keyed[K]
  def initialize: (K key) -> void
  def read: (K key) -> Integer?
end
class Cleaner[T]
  def initialize: (T item) -> void
  def pick: (Integer seed, T item) -> T
  def normalize: (T item) -> T
  def finish?: (T item) -> T
  def __rh_constructor_finish_pred: () -> Integer
  def item: () -> T
  def foo: () -> Integer
  def foo_: () -> Integer
  def class_foo: () -> Integer
  def self.foo: () -> Integer
  def self.foo_: () -> Integer
end
class Legacy[out U]
  def initialize: () -> void
end
class Outer[T]
  def initialize: (Legacy[T] item) -> void
end
class Deferred[T]
  def initialize: (T seed) -> void
  def store: (Legacy[T] item) -> void
end
"#,
        "helpers.rb",
    )
    .unwrap();
    rs.push_str(&rust::emit_library_classes(&helpers).unwrap());
    rs.push_str(&app_calls(roundhouse::project::BuildTarget::Rust));
    assert_eq!(untyped::Lookup::run(), 42);
    assert_eq!(untyped::Lookup::bare(), 43);
    assert_eq!(untyped::Tagged::run(), 42);
    assert_eq!(untyped::Tagged::bare(), 43);
    rs.push_str(
        r#"
#[derive(Clone)]
struct Article { id: i64 }
mod errors_ext;
fn main() {
    let named = NamedParams::new(true, "x".to_string());
    assert_eq!((named.first(), named.second(), named.count()), (true, "x".to_string(), 1));
    for (flag, expected) in [(true, "y"), (false, "z")] {
        let selector = Selector::<i64>::default();
        let rows = vec![Some(if flag { 1 } else { 2 })];
        assert_eq!(selector.choose(flag, vec![1], vec![2]).items, rows);
        assert_eq!(selector.pick(flag, vec![1], vec![2]).items, rows);
        assert_eq!(selector.last(vec![3]).items, [Some(3)]);
        let mut slots = Slots::new("x".to_owned());
        let selected = if flag { "y" } else { "x" };
        assert_eq!(slots.loop_choice("x".into(), "y".into(), flag), selected);
        assert_eq!(slots.case_choice("x".into(), "y".into(), "z".into(), flag), expected);
        assert_eq!(slots.rescue_choice("x".into(), "y".into(), "z".into(), flag), selected);
        assert_eq!(slots.marker(), 0);
        assert_eq!(slots.branch_values("x".into(), "y".into(), "z".into(), flag), vec![expected]);
        assert_eq!(slots.marker(), 9);
        assert_eq!(slots.temporary("unused".into(), flag), "x");
        assert_eq!(slots.marker(), if flag { 1 } else { 9 });
        let mut probe = Slots::new(0_i64);
        assert_eq!(probe.choose(1, 2, flag), vec![if flag { 2 } else { 1 }]);
        assert_eq!(probe.marker(), if flag { 9 } else { 0 });
        assert_eq!(probe.nested_choice(1, 2, true, flag), vec![if flag { 2 } else { 1 }]);
        assert_eq!(probe.nested_choice(1, 2, false, flag), vec![1]);
    }
    let mut late = LateSlot::<i64>::new();
    assert!(late.missing());
    assert_eq!((late.choose(7), late.present(7)), (7, 7));
    late.relay(None, Some(2));
    assert_eq!((late.choose(7), late.present(7)), (2, 2));
    let mut guarded = GuardedSlot::<i64>::new();
    guarded.relay(Some(1), None);
    assert!(guarded.missing());
    guarded.relay(None, Some(2));
    assert!(!guarded.missing());
    assert_eq!(guarded.x, Some(2));
    guarded.guarded(None, Some(3));
    guarded.guarded(Some(4), None);
    assert_eq!(guarded.x, Some(3));
    // The Rust class stores Option<T>. A Ruby caller reading these
    // collections sees a single nullable element even for T = Integer?.
    let slots = Slots::new(Some(42_i64));
    assert_eq!(slots.items, vec![Some(Some(42))]);
    assert_eq!(slots.labels["x"], Some(Some(42)));
    let stored = StoredSlots::new(slots);
    assert_eq!(stored.items, vec![Some(42)]);
    assert_eq!(stored.labels["x"], Some(42));
    let missing = StoredSlots::new(Slots::new(None::<i64>));
    assert_eq!(missing.items, vec![None]);
    assert_eq!(missing.labels["x"], None);
    assert_eq!(probe_read_list(), vec![Some(42_i64)]);
    assert_eq!(probe_nested_read(), Some(42_i64));
    assert_eq!(probe_nested_optional(), None::<i64>);
    assert_eq!(probe_direct_read(), Some(42_i64));
    assert_eq!(probe_local_read(), None::<i64>);
    let slots = Slots::new("x".to_owned());
    assert_eq!(slots.mutate_argument("", ""), 2);
    assert_eq!(slots.mutate_argument("", "abc"), 4);
    assert_eq!(slots.borrowed_sizes("", "abc", true, 3, None), 45);
    assert_eq!(slots.borrowed_sizes("", "abc", false, 3, Some("ok".into())), 12);
    assert_eq!(slots.copy_sizes("abc", "x", 3), 7);
    assert_eq!(slots.copy_sizes("abc", "x", 0), 0);
    let mut triple = TripleRead::new((1_i64, 2, 3));
    assert_eq!(triple.read(), Some(2));
    assert_eq!(triple.read(), Some(3));
    assert_eq!(TupleUser::nil_pair().value(), None);
    assert!(TupleUser::nil_pair().empty());
    assert_eq!(triple.at(1), Some(2));
    assert_eq!(triple.at(-1), Some(3));
    assert_eq!(triple.at(-4), None);
    assert_eq!(triple.missing(), None);
    assert!(triple.absent());
    let pick = |text| TupleUser::pick_pair(text, (1, "a".into()), (2, "b".into())).item().unwrap().0;
    assert_eq!(pick(None), 2);
    assert_eq!(pick(Some(String::new())), 1);
    assert_eq!(TupleUser::sequence_pair(true).item(), Some((42, "x".to_owned())));
    assert_eq!(TupleUser::sequence_pair(false).item(), Some((7, "y".to_owned())));
    assert_eq!(TupleUser::optional_pair(true).item(), Some((42, "x".to_owned())));
    assert_eq!(TupleUser::optional_pair(false).item(), None);
    assert_eq!(TupleUser::nil_pair().item(), (42, ()));
    let mut guarded_tuple = GuardedTuple::<i64>::new();
    assert_eq!(guarded_tuple.first(), None);
    guarded_tuple.put((42, "x".to_owned()));
    assert_eq!(guarded_tuple.first(), Some(42));
    assert_eq!(TupleUser::single(), 42);
    assert_eq!(TupleUser::wide(), 42);
    assert_eq!(TupleUser::pair().first(), 42);
    assert_eq!(TupleUser::assigned().first(), 42);
    let mut discard = TripleRead::new((1_i64, 2, 3));
    discard.discard();
    assert_eq!(discard.step(), 2);
    assert_eq!(TupleUser::pair().item(), (42, "x".to_owned()));
    assert_eq!(TupleUser::triple().item(), ("a".into(), ("b".into(), 42), "c".into()));
    assert_eq!(slots.items(), vec![Some("x".to_owned())]);
    assert_eq!(slots.labels()["x"].as_deref(), Some("x"));
    assert_eq!(slots.values(), vec!["x"]);
    assert_eq!(slots.via_local(), vec!["x"]);
    let copies = slots.copies("ok".to_owned());
    assert_eq!(copies["a"], copies["b"]);
    assert_eq!(slots.count(), 42);
    for (key, expected) in [("a", Some(42)), ("b", None), ("missing", None)] {
        assert_eq!(Table::fetch(key), expected);
        assert_eq!(Table::absent(key), expected.is_none());
        assert_eq!(Table::reboxed(key), expected);
        let table = Table::new(std::collections::HashMap::from([("a".to_owned(), Some(42)), ("b".to_owned(), None)]));
        assert_eq!(ForwardBox::wrap(table, key).value(), expected);
        assert_eq!(ForwardBox::read_or(key), expected.unwrap_or(0));
    }
    assert_eq!(Table::unwrap(Table::new(Default::default())), Some(42));
    assert_eq!(slots.repeat_choice("x".into(), "y".into(), 2), "y");
    assert_eq!(slots.decrement("x".into(), 2.5), 1.5);
    assert_eq!(slots.step(2.5), 1.5);
    assert_eq!(slots.reset_step(None, false), -1.0);
    assert_eq!(slots.reset_step(Some(5.0), true), 1.0);
    assert_eq!(slots.suffix("x".into(), "abc"), "abcx");
    assert_eq!(slots.copy_suffix("x".into(), "abc", "def"), "defx");
    assert_eq!(Shadowed::new(0).width(Some(4), None), 4);
    assert_eq!(Shadowed::new(0).width(None, Some(123)), 3);
    assert_eq!(slots.change_count(Some(1.5), None), 0);
    assert_eq!(slots.change_count(None, Some(3)), 4);
    assert_eq!(slots.shift_count(None, Some(2), true), None);
    assert_eq!(slots.shift_count(Some(4), None, true), None);
    assert_eq!(slots.shift_count(Some(4), None, false), Some(5));
    assert_eq!(slots.twice(None, Some(3), None), 3);
    assert_eq!(slots.twice(None, Some(3), Some(5)), 6);
    assert_eq!(slots.replace_present(Some(4), None), 0);
    assert_eq!(slots.replace_present(Some(4), Some(3)), 3);
    assert_eq!(slots.delayed_guard(Some(4), None), 0);
    assert_eq!(slots.delayed_guard(None, Some(3)), 4);
    assert_eq!(slots.change_counter(Some(4), None), 0.0);
    assert_eq!(slots.change_counter(None, Some(2.5)), -0.5);
    assert_eq!(slots.replace_count(4, None), 4);
    assert_eq!(slots.replace_count(4, Some(8)), 9);
    assert_eq!(slots.increment_present("x".into(), None), 0);
    assert_eq!(slots.increment_present("x".into(), Some(9)), 10);
    assert_eq!(slots.decrement_present(None), None);
    assert_eq!(slots.decrement_present(Some(2.5)), Some(1.5));
    assert_eq!(slots.guarded_step(None), 0.0);
    assert_eq!(slots.guarded_step(Some(2.5)), 1.5);
    assert_eq!(slots.guarded_countdown(None, true), 0.0);
    assert_eq!(slots.guarded_countdown(Some(2.5), true), 1.5);
    assert_eq!(slots.guarded_countdown(Some(2.5), false), -0.5);
    assert_eq!(slots.guarded_choice("x".into(), "y".into(), None), "x");
    assert_eq!(slots.guarded_choice("x".into(), "y".into(), Some(2.5)), "y");
    assert_eq!(slots.select_length(None, "aa", "b", true), 2);
    assert_eq!(slots.select_length(None, "aa", "b", false), 1);
    assert_eq!(slots.select_length(Some("x".into()), "aa", "b", false), 2);
    assert_eq!(slots.after_reset(None, Some(1), None), None);
    assert_eq!(slots.after_reset(None, None, Some(2)), Some(2));
    assert_eq!(slots.after_reset(Some("x".into()), None, None), Some(0));
    assert_eq!(slots.float_choice("x".into(), "y".into(), 2.0), "y");
    assert_eq!(slots.float_choice("x".into(), "y".into(), 0.0), "x");
    let mut slot = ForwardBox::new(Some(1_i64));
    slot.put_present(Some(2));
    slot.put_present(None);
    assert_eq!(slot.or_else(42), 2);
    assert_eq!(slot.put_branch(Some(3), None), Some(3));
    assert_eq!(slot.put_branch(None, Some(4)), Some(4));
    assert_eq!(slot.or_else(42), 3);
    slot.put(None);
    assert_eq!(slot.or_else(42), 42);
    assert_eq!(ForwardBox::make(42).value(), Some(42));
    assert_eq!(probe_factory(), 42);
    for x in [Some(42_i64), None] {
        assert_eq!(NullableResult::list(x), vec![x, None]);
        assert_eq!(NullableResult::map_values(x)["key"], x);
        assert_eq!(NullableResult::choose(x.is_some()), x);
        assert_eq!(NullableResult::forward(x.is_some()), x);
        assert_eq!(NullableResult::branch(x.is_some(), false), x);
        assert_eq!(NullableResult::pick(x.is_some()), x);
        assert_eq!(NullableResult::select_value(x.is_some()), x);
    }
    assert_eq!(NullableResult::branch(false, true), Some(2));
    assert_eq!(NullableResult::reverse(true), None);
    assert_eq!(NullableResult::reverse(false).as_deref(), Some("ok"));
    let ratings = Ratings::<i64>::new(std::collections::HashMap::from([
        ("ok".to_string(), Some(42)), ("nil".to_string(), None),
    ]));
    assert_eq!(ratings.lookup("ok", 1), 42);
    assert_eq!(ratings.or_nil("ok"), Some(42));
    for key in ["nil", "absent"] {
        assert_eq!(ratings.lookup(key, 1), 1);
        assert_eq!(ratings.optional(key, Some(2)), Some(2));
        assert_eq!(ratings.optional(key, None), None);
    }
    let index = IndexBox::<i64>::new(Default::default());
    assert_eq!(index.lookup("absent", 1), 1);
    assert_eq!(index.optional("absent", Some(2)), Some(2));
    assert_eq!(index.optional("absent", None), None);
    assert_eq!(index.or_nil("absent"), None);
    assert_eq!(Bag::new(42_i64).items(), vec![None]);
    assert_eq!(Bag::new(42_i64).map()["x"], None);
    assert_eq!(Twin::new(42_i64).nested()["outer"]["inner"], 42);
    assert_eq!(Twin::new(42_i64).nullable_field()["key"], Some(42));
    let index = Keys::new(vec![1_i64]);
    assert_eq!(index.lookup(std::collections::HashMap::from([(vec![1], "one".into())])).as_deref(), Some("one"));
    // Only the key inherits the nested class's Eq + Hash bounds.
    let index = NestedIndex::new(7_i64, 1.5_f64);
    assert_eq!(index.read(7), Some(1));
    assert_eq!(index.read(8), None);
    let cleaner = Cleaner::new(1_i64);
    assert_eq!(cleaner.item(), 1);
    assert_eq!(cleaner.normalize(2), 2);
    assert_eq!(cleaner.__rh_constructor_finish_pred(), 12);
    assert_eq!((cleaner.foo(), cleaner.foo_(), cleaner.class_foo()), (1, 2, 3));
    assert_eq!((Cleaner::class_foo_(), Cleaner::class_foo__()), (4, 5));
    let _outer = Outer::<i64>::new(Legacy::new());
    let _deferred = Deferred::new(1_i64);
    assert!(Factory::make().enabled());
    assert_eq!(Factory::new("x".to_string(), false).answer(), 7);
    assert_eq!(MapLookup::<i64>::default().lookup(std::collections::HashMap::from([(1, "one".into())]), 1).as_deref(), Some("one"));
    let empty: Vec<Option<i64>> = probe_empty_items();
    let entries: std::collections::HashMap<String, Option<i64>> = probe_empty_entries();
    assert!(empty.is_empty() && entries.is_empty());
    assert_eq!(probe_nullable(), None::<i64>);
    assert_eq!(probe_nullable_merge()["c"], Some(2_i64));
    assert_eq!(probe_string_echo(), "ok");
    assert_eq!(probe_nil_key()[&()], 1);
    assert_eq!(probe_nested_nil()["x"], vec![()]);
    assert_eq!(probe_paired(), vec![None::<i64>]);
    assert_eq!(probe_paired_map()["x"], None::<i64>);
    assert_eq!(probe_nils(), vec![()]);
    assert_eq!(probe_nil_map().get("x"), Some(&()));
    assert_eq!(probe_wrapped(), 17);
    assert_eq!(probe_add(), 4);
    assert_eq!(probe_self()["answer"], 42);
    assert_eq!(probe_bare()["answer"], 17);
    assert_eq!(probe_other()["b"], 2);
    assert_eq!(probe_singleton(), 8);
    assert_eq!(probe_merge()["b"], 2);
    assert!(probe_predicate());
    assert_eq!(probe_copy(), "test");
    assert_eq!(probe_explicit(), 23);
    assert_eq!(probe_seed(), 17);
    assert_eq!(probe_keyword(), 42);
    let store = Store::new(std::collections::HashMap::from([(1_i64, "one".to_owned())]));
    assert_eq!(store.read(1), "one");
    assert_eq!(store.maybe(2), None);
    assert_eq!(store.explicit(1), "one");
    assert_eq!(store.indirect(1), "one");
    assert_eq!(store.prefixed(1), "one");
    assert!(store.empty().is_empty());
    assert_eq!(store.guard(1, true), "one");
    assert_eq!(store.choose(2, 1, false), "one");
    assert_eq!(store.optional(2), None);
    let nullable = Store::new(std::collections::HashMap::from([(1_i64, None::<String>)]));
    assert_eq!(nullable.explicit(1), None);
    assert_eq!(nullable.explicit(2), None);
    assert_eq!(nullable.read(2), None);
    assert_eq!(nullable.again(2), None);
    let boxed = Labels::new(std::collections::HashMap::from([("key".to_owned(), Box::new(42_i64))]));
    assert_eq!(NestedReader::new(boxed).fetch().value(), 42);
    let labels = Labels::new(std::collections::HashMap::from([("one".to_owned(), 1_i64)]));
    assert_eq!(labels.read("one"), 1);
    assert_eq!(labels.keep("one", 42), 42);
    assert_eq!(labels.nullable(42)["key"], Some(42));
    assert_eq!(labels.plain(42)["key"], 42);
    assert_eq!(labels.maybe("two"), None);
    assert_eq!(probe_named_map()["answer"], 42);
    assert_eq!(probe_records()[0]["answer"], 42);
    assert_eq!(probe_options()["answer"], 42);
    assert_eq!(probe_nested()["outer"]["inner"], 1);
    assert_eq!(probe_missing()["a"], Some(1));
    assert_eq!(probe_missing()["b"], None);
    assert_eq!(probe_strings()["a"].as_deref(), Some("x"));
    assert_eq!(probe_ratings()["a"], Some(1));
    assert_eq!(probe_full(), [Some(1)]);
    assert_eq!(probe_scores(), [Some(1), None]);
    assert_eq!(probe_array(), ["a", "b"]);
    assert_eq!(probe_map()["a"], "x");
    assert_eq!(probe_optional(), Some(42));
    let (): () = probe_nil();
    assert_eq!(probe_answer(), 42);
    assert_eq!(probe_instance(), "ok");
    assert_eq!(probe_class(), 7);
    assert_eq!(Box::default_value(), 42);
    assert_eq!(Box::number().get_value(), 42);
    assert_eq!(Box::text().read(), "ok");
    assert_eq!(Consumer::mapping()["a"], "b");
    let cache = Cache::new(std::collections::HashMap::from([(1_i64, "one".to_owned())]));
    assert_eq!(cache.lookup(1).as_deref(), Some("one"));
    assert_eq!(cache.lookup(2), None);
    assert_eq!(cache.fallback(1), "one");
    assert_eq!(cache.fallback(2), "absent");
    assert_eq!(cache.fetch_key(1).as_deref(), Some("one"));
    assert_eq!(cache.fetch_key(2), None);
    assert_eq!(GenericFlow::make().item(), 42);
    let flow = GenericFlow::new(1);
    assert_eq!(flow.run(1, 2, true), [2, 2]);
    assert_eq!(flow.run(1, 2, false), [1, 1]);
    assert_eq!(NullableKeys::new(42).items()[&Some(42)], "value");
    assert_eq!(IndexSlot::run(), "key");
    assert!(OptionalList::<Article>::new(None).missing());
    assert!(OptionalList::new(Some(vec![Article { id: 1 }])).present());
    assert_eq!(Pair::new(2_i64, true, true).first(), 2);
    let mut pair = Pair::new(1_i64, true, false);
    pair.replace(3_i64);
    assert_eq!(pair.first(), 3);
    let number: i64 = Box::new(42_i64).value();
    assert_eq!(number, 42);
    let text = Box::new(String::from("hello"));
    assert_eq!(text.value(), "hello");
    assert_eq!(text.value(), "hello");
    let article: Article = Box::new(Article { id: 7 }).value();
    assert_eq!(article.id, 7);
    assert_eq!(Consumer::labels(), ["left", "right"]);
    assert_eq!(Consumer::optional_numbers(), [Some(1), None]);
    assert_eq!(UseBox::forward(None), None);
    assert_eq!(UseBox::forward(Some(42)), Some(42));
    assert_eq!(UseBox::wrapped(), Some(42));
    assert_eq!(Consumer::number(), 42);
    assert_eq!(Consumer::text(), "hello");
    let () = Consumer::nil_slot((1, ())).value();
    let () = Consumer::past_end((1, 2)).value();
    assert_eq!(Consumer::optional_slot((1, ())).value(), None);
    assert_eq!(Consumer::optional_miss((1, 2)).value(), None);
    assert!(Consumer::saved_nil((1, 2)));
    assert!(Consumer::boxed_nil((1, 2)));
    assert_eq!(Consumer::article(article).id, 7);
}
"#,
    );
    // A shadowed loop counter would hang the probe.
    assert!(!rs.contains("let mut n = n -"), "{rs}");
    std::fs::write(dir.join("errors_ext.rs"), include_str!("../runtime/rust/errors_ext.rs")).unwrap();
    std::fs::write(dir.join("main.rs"), rs).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}

#[test]
#[ignore = "requires kotlinc and java"]
fn kotlin_box_runs() {
    let dir = scratch::dir("kotlin-box");
    let (_, mut kt) = generated();
    let extra = parse_library_with_rbs(
        br#"
class Selection
  def initialize(item, fallback, flag)
    if flag; @value = item; else; @value = fallback; end
  end
  def value; @value; end
  def self.empty; return {}; end
  def self.list; return []; end
end
"#,
        "class Selection[T]\n @value: T\n def initialize: (T item, T fallback, bool flag) -> void\n def value: () -> T\n def self.empty: () -> untyped\n def self.list: () -> untyped\nend",
        "selection.rb",
    ).unwrap();
    kt.push_str(&kotlin::emit_library_class_result(&extra[0]).unwrap());
    // This single-class entry point registers each signature as it emits.
    // Feed dependencies first, as the project emitter does in its pre-scan.
    for class in parse_library_with_rbs(TUPLE_SOURCE, TUPLE_SIG, "read.rb").unwrap() {
        kt.push_str(&kotlin::emit_library_class_result(&class).unwrap());
    }
    let source = parse_library_with_rbs(
        b"class Choice\n def self.choose(flag); flag ? [42, 7] : [\"x\", 7]; end\nend",
        "class Choice\n def self.choose: (bool flag) -> ([Integer,Integer] | [String,Integer])\nend",
        "choice.rb",
    ).unwrap();
    kt.push_str(&kotlin::emit_library_class_result(&source[0]).unwrap());
    // A shadowed loop condition would make the JVM smoke test hang.
    assert!(!kt.contains("val flag = false"), "{kt}");
    assert!(!kt.contains("var n = n -"), "{kt}");
    kt.push_str(&app_calls(roundhouse::project::BuildTarget::Kotlin));
    let guarded = parse_library_with_rbs(
        br#"
class Guarded
  def initialize(item)
    @value = item
  end
  def value
    @value
  end
  def required
    if @value.nil? then "" else @value end
  end
end
"#,
        "class Guarded\n  def initialize: (String? item) -> void\n  def value: () -> String?\n  def required: () -> String\nend",
        "guarded.rb",
    ).unwrap();
    kt.push_str(&kotlin::emit_library_class_result(&guarded[0]).unwrap());
    let by_case = parse_library_with_rbs(
        br#"
class ByCase
  def initialize(h); @h=h; end
  def lookup(k, fallback, mode)
    case mode
    when 1 then @h[k]
    else
      n = fallback
      @h[n]
    end
  end
end
"#,
        "class ByCase[K,V]\n def initialize: (Hash[K,V] h) -> void\n def lookup: (K k, K fallback, Integer mode) -> V\nend",
        "by_case.rb",
    ).unwrap();
    kt.push_str(&kotlin::emit_library_class_result(&by_case[0]).unwrap());
    kt.push_str(
        r#"
class Article(val id: Long)
fun main() {
    val named = NamedParams(true, "x")
    check(named.first() && named.second() == "x" && named.count() == 1L)
    check(Selection(1L, 2L, true).value() == 1L)
    check(Selection(1L, 2L, false).value() == 2L)
    check(Selection.empty() == emptyMap<String, Any?>())
    check(Selection.list() == emptyList<Any?>())
    check(GenericFlow.make().item() == 42L)
    val flow = GenericFlow(1L)
    check(flow.run(1L, 2L, true) == listOf(2L, 2L))
    check(flow.run(1L, 2L, false) == listOf(1L, 1L))
    check(NullableKeys(42L).items()[42L] == "value")
    check(ForwardBox.make(42L).value() == 42L)
    check(probeFactory() == 42L)
    for (x in listOf(42L, null)) {
        check(NullableResult.list(x) == listOf(x, null))
        check(NullableResult.mapValues(x) == mapOf("key" to x))
        check(NullableResult.choose(x != null) == x)
        check(NullableResult.forward(x != null) == x)
        check(NullableResult.branch(x != null, false) == x)
        check(NullableResult.pick(x != null) == x)
        check(NullableResult.selectValue(x != null) == x)
    }
    check(NullableResult.branch(false, true) == 2L)
    check(NullableResult.reverse(true) == null)
    check(NullableResult.reverse(false) == "ok")
    val ratings = Ratings<Long>(mutableMapOf("ok" to 42L, "nil" to null))
    check(ratings.lookup("ok", 1L) == 42L)
    check(Ratings<Boolean>(mutableMapOf("no" to false)).lookup("no", true))
    check(ratings.orNil("ok") == 42L)
    for (key in listOf("nil", "absent")) {
        check(ratings.lookup(key, 1L) == 1L)
        check(ratings.optional(key, 2L) == 2L)
        check(ratings.optional(key, null) == null)
    }
    val index = IndexBox<Long>(mutableMapOf())
    check(index.lookup("absent", 1L) == 1L)
    check(index.optional("absent", 2L) == 2L)
    check(index.optional("absent", null) == null)
    check(index.orNil("absent") == null)
    check(Bag(42L).items() == listOf(null))
    check(Bag(42L).map() == mapOf("x" to null))
    for ((flag, expected) in mapOf(true to "y", false to "z")) {
        val slots = Slots("x")
        val selected = if (flag) "y" else "x"
        check(slots.loopChoice("x", "y", flag) == selected)
        check(slots.caseChoice("x", "y", "z", flag) == expected)
        check(slots.rescueChoice("x", "y", "z", flag) == selected)
        check(slots.marker() == 0L)
        check(slots.branchValues("x", "y", "z", flag) == listOf(expected))
        check(slots.marker() == 9L)
        check(slots.temporary("unused", flag) == "x")
        check(slots.marker() == if (flag) 1L else 9L)
        val probe = Slots(0L)
        check(probe.choose(1L, 2L, flag) == listOf(if (flag) 2L else 1L))
        check(probe.marker() == if (flag) 9L else 0L)
        check(probe.nestedChoice(1L, 2L, true, flag) == listOf(if (flag) 2L else 1L))
        check(probe.nestedChoice(1L, 2L, false, flag) == listOf(1L))
    }
    val guarded = GuardedSlot<Long>()
    guarded.relay(1L, null)
    check(guarded.missing())
    guarded.relay(null, 2L)
    check(!guarded.missing() && guarded.x == 2L)
    guarded.guarded(null, 3L)
    guarded.guarded(4L, null)
    check(guarded.x == 3L)
    check(probeReadList() == listOf(42L))
    check(probeNestedRead() == 42L)
    check(probeNestedOptional() == null)
    check(probeDirectRead() == 42L)
    check(probeLocalRead() == null)
    val slots = Slots("x")
    check(slots.mutateArgument("", "") == 2L)
    check(slots.mutateArgument("", "abc") == 4L)
    check(slots.borrowedSizes("", "abc", true, 3L, null) == 45L)
    check(slots.borrowedSizes("", "abc", false, 3L, "ok") == 12L)
    check(slots.copySizes("abc", "x", 3L) == 7L)
    check(slots.copySizes("abc", "x", 0L) == 0L)
    val values = WidenValues<Long>().nullable(mutableListOf(7L), mutableMapOf("a" to 8L))
    check(values.pair == Pair(listOf(7L), mapOf("a" to 8L)))
    val resultOnly = ResultOnly<Long, Long>()
    check(resultOnly.empty().item == Pair(null, "x"))
    check(resultOnly.present(7L).item == Pair(7L, "x"))
    val cond = ConditionalValue<Long,Long,Long,Long>()
    for (flag in listOf(true, false)) {
        val expected = if (flag) 7L else 42L
        check(cond.branch(flag, 7L).item?.first == listOf(expected))
        check(cond.mapping(flag, 7L).item?.first == mapOf("a" to expected))
        check(cond.sequence(flag, 7L).item?.first == listOf(expected))
        check(cond.logical(flag, 7L).item?.first == listOf(if (flag) 7L else false))
    }
    val tupleReturn = TupleReturn<Long>()
    val nestedValue = NestedValue(8L)
    check(tupleReturn.boxed(nestedValue).item?.first === nestedValue)
    check(tupleReturn.inlineList(7L).item?.first == listOf(7L))
    check(tupleReturn.inlineMap(7L).item?.first == mapOf("a" to 7L))
    check(tupleReturn.nested(7L).item?.first == listOf(mapOf("a" to 7L), 42L))
    val tupleRead = TupleRead(Pair(42L, "x"))
    check(tupleRead.at(-2) == 42L && tupleRead.at(1) == "x")
    check(tupleRead.at(2) == null && tupleRead.missing() == null)
    val source = TupleSource(Pair(mutableListOf(7L), "a"))
    check(source.widen(mutableListOf(5L)).a.first[0] == 5L)
    check(source.list(mutableListOf(9L)).a.first[0] == 9L)
    check(source.direct().a.first[0] == 7L && source.direct().b.first[0] == "x")
    check(source.select(true).item[0].first[0] == 7L)
    check(source.select(false).item[0].first[0] == "x")
    val arrays = TupleMaker.mixed(Pair(mutableListOf(42L), "a"))
    check(arrays.item[0].first[0] == 42L && arrays.item[1].first[0] == "x")
    check(TupleMaker.variant(Pair("x", 5L)).item[1] == Pair("x", 5L))
    check(TupleMaker.variant(Choice.choose(false)).item[1] == Pair("x", 7L))
    check(TupleMaker.assigned(Sink()) == Pair(42L, "x"))
    check(TupleMaker.pick(Pair(42L, 7L)).item == listOf(Pair(42L, 7L), Pair(true, null)))
    val tripleRead = TripleRead(Triple(1L, 2L, 3L))
    check(tripleRead.read() == 2L)
    check(tripleRead.read() == 3L)
    check(TupleUser.nilPair().value() == null)
    check(TupleUser.nilPair().empty())
    check(tripleRead.at(1) == 2L)
    check(tripleRead.at(-1) == 3L)
    check(tripleRead.at(-4) == null)
    check(tripleRead.missing() == null)
    check(tripleRead.absent())
    check(TupleUser.pickPair(null, Pair(1L, "a"), Pair(2L, "b")).item()?.first == 2L)
    check(TupleUser.pickPair("", Pair(1L, "a"), Pair(2L, "b")).item()?.first == 1L)
    check(TupleUser.sequencePair(true).item() == Pair(42L, "x"))
    check(TupleUser.sequencePair(false).item() == Pair(7L, "y"))
    check(TupleUser.optionalPair(true).item() == Pair(42L, "x"))
    check(TupleUser.optionalPair(false).item() == null)
    check(TupleUser.nilPair().item() == Pair(42L, null))
    val guardedTuple = GuardedTuple<Long>()
    check(guardedTuple.first() == null)
    guardedTuple.put(Pair(42L, "x"))
    check(guardedTuple.first() == 42L)
    check(TupleUser.single() == 42L)
    check(TupleUser.wide() == 42L)
    check(TupleUser.pair().first() == 42L)
    check(TupleUser.assigned().first() == 42L)
    check(TupleUser.pair().item() == Pair(42L, "x"))
    check(TupleUser.triple().item() == Triple("a", Pair("b", 42L), "c"))
    check(slots.items() == listOf("x"))
    check(slots.labels()["x"] == "x")
    check(slots.values() == listOf("x"))
    check(slots.viaLocal() == listOf("x"))
    check(slots.copies("ok") == mapOf("a" to "ok", "b" to "ok"))
    check(slots.count() == 42L)
    for ((key, expected) in mapOf("a" to 42L, "b" to null, "missing" to null)) {
        check(Table.fetch(key) == expected)
        check(Table.absent(key) == (expected == null))
        check(Table.reboxed(key) == expected)
        val table = Table(mutableMapOf("a" to 42L, "b" to null))
        check(ForwardBox.wrap(table, key).value() == expected)
        check(ForwardBox.readOr(key) == (expected ?: 0L))
    }
    check(Table.unwrap(Table(mutableMapOf())) == 42L)
    check(slots.repeatChoice("x", "y", 2L) == "y")
    check(slots.decrement("x", 2.5) == 1.5)
    check(slots.step(2.5) == 1.5)
    check(slots.resetStep(null, false) == -1.0)
    check(slots.resetStep(5.0, true) == 1.0)
    check(slots.suffix("x", "abc") == "abcx")
    check(slots.copySuffix("x", "abc", "def") == "defx")
    check(slots.changeCount(1.5, null) == 0L)
    check(slots.changeCount(null, 3L) == 4L)
    check(slots.shiftCount(null, 2L, true) == null)
    check(slots.shiftCount(4L, null, true) == null)
    check(slots.shiftCount(4L, null, false) == 5L)
    check(slots.twice(null, 3L, null) == 3L)
    check(slots.twice(null, 3L, 5L) == 6L)
    check(slots.replacePresent(4L, null) == 0L)
    check(slots.replacePresent(4L, 3L) == 3L)
    check(slots.delayedGuard(4L, null) == 0L)
    check(slots.delayedGuard(null, 3L) == 4L)
    check(slots.changeCounter(4L, null) == 0.0)
    check(slots.changeCounter(null, 2.5) == -0.5)
    check(slots.replaceCount(4L, null) == 4L)
    check(slots.replaceCount(4L, 8L) == 9L)
    check(slots.incrementPresent("x", null) == 0L)
    check(slots.incrementPresent("x", 9L) == 10L)
    check(slots.decrementPresent(null) == null)
    check(slots.decrementPresent(2.5) == 1.5)
    check(slots.guardedStep(null) == 0.0)
    check(slots.guardedStep(2.5) == 1.5)
    check(slots.guardedCountdown(null, true) == 0.0)
    check(slots.guardedCountdown(2.5, true) == 1.5)
    check(slots.guardedCountdown(2.5, false) == -0.5)
    check(slots.guardedChoice("x", "y", null) == "x")
    check(slots.guardedChoice("x", "y", 2.5) == "y")
    check(slots.selectLength(null, "aa", "b", true) == 2L)
    check(slots.selectLength(null, "aa", "b", false) == 1L)
    check(slots.selectLength("x", "aa", "b", false) == 2L)
    check(slots.afterReset(null, 1L, null) == null)
    check(slots.afterReset(null, null, 2L) == 2L)
    check(slots.afterReset("x", null, null) == 0L)
    check(slots.floatChoice("x", "y", 2.0) == "y")
    check(slots.floatChoice("x", "y", 0.0) == "x")
    val slot = ForwardBox(1L)
    slot.putPresent(2L)
    slot.putPresent(null)
    check(slot.orElse(42L) == 2L)
    check(slot.putBranch(3L, null) == 3L)
    check(slot.putBranch(null, 4L) == 4L)
    check(slot.orElse(42L) == 3L)
    slot.put(null)
    check(slot.orElse(42L) == 42L)
    check(Lookup.run() == 42L)
    check(Lookup.bare() == 43L)
    check(Tagged.run() == 42L)
    check(Tagged.bare() == 43L)
    check(Twin.initialize("label") == 7L)
    check(Twin(42L).nested()["outer"]?.get("inner") == 42L)
    check(Twin(42L).nullableField()["key"] == 42L)
    val empty: MutableList<Long?> = probeEmptyItems()
    val entries: MutableMap<String, Long?> = probeEmptyEntries()
    check(empty.isEmpty() && entries.isEmpty())
    check(probeNullable() == null)
    check(probeNullableMerge()["c"] == 2L)
    check(probeStringEcho() == "ok")
    check(probeNilKey()[null] == 1L)
    check(probeNestedNil()["x"] == listOf(null))
    val paired: MutableList<Long?> = probePaired()
    val pairedMap: MutableMap<String, Long?> = probePairedMap()
    check(paired == listOf(null))
    check(pairedMap == mapOf("x" to null))
    check(probeNils() == listOf(null))
    check(probeNilMap() == mapOf("x" to null))
    check(probeWrapped() == 17L)
    check(probeAdd() == 4L)
    check(probeSelf()["answer"] == 42L)
    check(probeBare()["answer"] == 17L)
    check(probeOther()["b"] == 2L)
    check(probeSingleton() == 8L)
    check(probeMerge()["b"] == 2L)
    check(probePredicate())
    check(probeCopy() == "test")
    check(probeExplicit() == 23L)
    check(probeSeed() == 17L)
    check(probeKeyword() == 42L)
    val byCase = ByCase(mutableMapOf(1L to "one"))
    check(byCase.lookup(1L, 2L, 1L) == "one")
    check(byCase.lookup(2L, 1L, 0L) == "one")
    val store = Store(mutableMapOf(1L to "one"))
    check(store.read(1L) == "one")
    check(store.maybe(2L) == null)
    check(store.explicit(1L) == "one")
    check(store.indirect(1L) == "one")
    check(store.prefixed(1L) == "one")
    check(store.empty().isEmpty())
    check(store.guard(1L, true) == "one")
    check(store.guard(1L, false) == "one")
    check(store.choose(1L, 2L, true) == "one")
    check(store.choose(2L, 1L, false) == "one")
    check(store.optional(2L) == null)
    val nullable = Store(mutableMapOf<Long, String?>(1L to null))
    check(nullable.explicit(1L) == null)
    check(nullable.explicit(2L) == null)
    check(nullable.read(2L) == null)
    check(nullable.again(2L) == null)
    check(NestedReader(Labels(mutableMapOf("key" to Box(42L)))).fetch().value() == 42L)
    val labels = Labels(mutableMapOf("one" to 1L))
    check(labels.keep("one", 42L) == 42L)
    check(labels.nullable(42L)["key"] == 42L)
    check(labels.plain(42L)["key"] == 42L)
    check(labels.read("one") == 1L)
    check(labels.maybe("two") == null)
    check(probeNamedMap()["answer"] == 42L)
    check(probeRecords()[0]["answer"] == 42L)
    check(probeOptions()["answer"] == 42L)
    check(probeNested()["outer"]?.get("inner") == 1L)
    check(probeMissing() == mapOf("a" to 1L, "b" to null))
    check(probeStrings()["a"] == "x")
    check(probeRatings()["a"] == 1L)
    check(probeFull() == listOf(1L))
    check(probeScores() == listOf(1L, null))
    check(probeArray() == listOf("a", "b"))
    check(probeMap()["a"] == "x")
    check(probeOptional() == 42L)
    probeNil()
    check(probeAnswer() == 42L)
    check(probeInstance() == "ok")
    check(probeClass() == 7L)
    check(Box.defaultValue() == 42L)
    check(Box.number().getValue() == 42L)
    check(Box.text().read() == "ok")
    check(Consumer.mapping()["a"] == "b")
    val number: Long = Box(42L).value()
    check(number == 42L)
    val text: String = Box("hello").value()
    check(text == "hello")
    val article = Article(7L)
    val same: Article = Box(article).value()
    check(same === article)
    check(Consumer.labels() == listOf("left", "right"))
    check(Consumer.optionalNumbers() == listOf(1L, null))
    check(UseBox.forward(null) == null)
    check(UseBox.forward(42L) == 42L)
    check(UseBox.wrapped() == 42L)
    check(Guarded(null).required() == "")
    check(Guarded("ok").required() == "ok")
    check(Consumer.number() == 42L)
    check(Consumer.text() == "hello")
    check(Consumer.nilSlot(Pair(1L, null)).value() == null)
    check(Consumer.pastEnd(Pair(1L, 2L)).value() == null)
    check(Consumer.optionalSlot(Pair(1L, null)).value() == null)
    check(Consumer.optionalMiss(Pair(1L, 2L)).value() == null)
    check(Consumer.savedNil(Pair(1L, 2L)))
    check(Consumer.boxedNil(Pair(1L, 2L)))
    check(Consumer.article(article) === article)
}
"#,
    );
    std::fs::write(dir.join("Main.kt"), kt).unwrap();
    run(Command::new("kotlinc").current_dir(&dir).args([
        "Main.kt",
        "-include-runtime",
        "-d",
        "probe.jar",
    ]));
    run(Command::new("java")
        .current_dir(&dir)
        .args(["-jar", "probe.jar"]));
}

fn box_app(prefix: &str) -> std::path::PathBuf {
    let dir = scratch::dir(prefix);
    for (path, source) in [
        ("lib/box.rb", std::str::from_utf8(SOURCE).unwrap()),
        ("sig/box.rbs", SIG),
    ] {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, source.split_once("class Consumer").unwrap().0).unwrap();
    }
    dir
}

#[test]
fn application_sidecar_supplies_the_generic_library_and_model_call() {
    let dir = box_app("generic-sidecar");
    for sub in ["app/models", "db"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::write(dir.join("db/schema.rb"), "ActiveRecord::Schema.define do\n  create_table :articles do |t|\n    t.string :title\n  end\nend\n").unwrap();
    std::fs::write(dir.join("app/models/article.rb"), "class Article < ActiveRecord::Base\n  def self.boxed\n    Box.new(42)\n  end\n  def self.boxed_number\n    Box.new(42).value\n  end\nend\n").unwrap();
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let method = app
        .models
        .iter()
        .flat_map(|m| m.methods())
        .find(|m| m.name.as_str() == "boxed_number")
        .unwrap();
    assert_eq!(method.body.ty, Some(Ty::Int));
    use roundhouse::project::{BuildTarget, target_files};
    let ruby = target_files(&app, &dir, BuildTarget::Ruby).unwrap();
    let sidecar = |file: &str| {
        &ruby
            .iter()
            .find(|(name, _)| name.ends_with(file))
            .unwrap()
            .1
    };
    let declaration = sidecar("app/models/box.rbs");
    let caller = sidecar("app/models/article.rbs");
    assert!(
        declaration.lines().any(|l| l.trim() == "class Box"),
        "{declaration}"
    );
    assert!(
        caller.contains("def self.boxed:") && !caller.contains("Box["),
        "{caller}"
    );
    let models = roundhouse::emit::ruby::emit_lowered_models(&app);
    let standalone = &models
        .iter()
        .find(|f| f.path.ends_with("article.rbs"))
        .unwrap()
        .content;
    assert!(
        standalone.contains("def self.boxed:") && !standalone.contains("Box["),
        "{standalone}"
    );
    // Both TypeScript backends already emitted the unparameterized
    // class. Parsing its binder must preserve the gradual field type.
    for target in [BuildTarget::Typescript, BuildTarget::TypescriptWorker] {
        let (files, diagnostics) =
            roundhouse::emit::diagnostics::scope(|| target_files(&app, &dir, target).unwrap());
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let boxed = &files
            .iter()
            .find(|(name, _)| name.ends_with("app/models/box.ts"))
            .unwrap()
            .1;
        assert!(boxed.contains("value: any"), "{boxed}");
    }
    for (target, path, declaration, caller, signature) in [
        (
            BuildTarget::Rust,
            "src/models/box.rs",
            "struct Box<T>",
            "src/models/article.rs",
            "fn boxed_number() -> i64",
        ),
        (
            BuildTarget::Kotlin,
            "src/main/kotlin/app/models/Box.kt",
            "class Box<T>",
            "src/main/kotlin/app/models/Article.kt",
            "fun boxedNumber(): Long",
        ),
    ] {
        let (files, diagnostics) =
            roundhouse::emit::diagnostics::scope(|| target_files(&app, &dir, target).unwrap());
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let boxed = &files
            .iter()
            .find(|(name, _)| name.ends_with(path))
            .unwrap()
            .1;
        let expected = if target == BuildTarget::Rust {
            [
                "self.value()",
                "fn number() -> Box<i64>",
                "fn text() -> Box<String>",
            ]
        } else {
            [
                "this.value()",
                "fun number(): Box<Long>",
                "fun text(): Box<String>",
            ]
        };
        for snippet in expected {
            assert!(boxed.contains(snippet), "{path} lacks {snippet}: {boxed}");
        }
        for (file, snippet) in [(path, declaration), (caller, signature)] {
            let (_, code) = files.iter().find(|(name, _)| name.ends_with(file)).unwrap();
            assert!(code.contains(snippet), "{file} lacks {snippet}");
        }
    }
}

#[test]
fn constructors_reserve_trailing_arguments_and_match_nullable_patterns() {
    for (signature, params, args) in [
        (
            "*String labels, T value",
            "*labels, value",
            "\"a\", \"b\", 42",
        ),
        ("?String label, T value", "label = nil, value", "42"),
        ("T? value", "value", "42"),
        (
            "?String label, T value, tag: Integer",
            "label = nil, value, tag:",
            "42, tag: 0",
        ),
        ("Hash[Symbol, T] value", "value", "{tag: 42}"),
        ("Array[T] value, T other", "value, other", "[], 42"),
        ("T value, Array[T] other", "value, other", "42, []"),
        ("Hash[String, T?] value, T other", "value, other", "{}, 42"),
        ("Array[Array[T]] value, T other", "value, other", "[[]], 42"),
        ("value: T", "value:", "value: 42"),
        ("?value: T", "value: nil", "value: 42"),
        ("**T value", "**value", "tag: 42"),
    ] {
        let source = format!(
            "class Holder\n def initialize({params})\n @value = value\n end\nend\nclass Use\n def self.run\n Holder.new({args})\n end\nend"
        );
        let sig = format!(
            "class Holder[T]\n def initialize: ({signature}) -> void\nend\nclass Use\n def self.run: () -> Holder[Integer]\nend"
        );
        let classes = parse_library_with_rbs(source.as_bytes(), &sig, "holder.rb").unwrap();
        assert_eq!(
            print_ty(classes[1].method_at(0).body.ty.as_ref().unwrap()),
            "Holder[Integer]",
            "{signature}"
        );
    }
}

#[test]
fn rest_bindings_preserve_agreement_and_erase_conflicts() {
    let classes = parse_library_with_rbs(
        b"class Same\n def initialize(*items); @items = items; end\nend\nclass Use\n def self.ok; Same.new(1,2); end\n def self.mixed; Same.new(1, \"x\"); end\nend",
        "class Same[T]\n def initialize: (*T items) -> void\nend\nclass Use\n def self.ok: () -> Same\n def self.mixed: () -> Same\nend",
        "rest.rb",
    ).unwrap();
    for method in classes[1].methods() {
        let expected = if method.name.as_str() == "ok" {
            "Same[Integer]"
        } else {
            "Same[untyped]"
        };
        assert_eq!(print_ty(method.body.ty.as_ref().unwrap()), expected);
    }
}

#[test]
fn rust_nil_argument_with_no_other_evidence_keeps_the_fallback_type() {
    let classes = parse_library_with_rbs(
        br#"class Maybe
  def initialize(x); @x=x; end
  def ok; true; end
  def echo(x); x; end
end
class Use
  def self.run; Maybe.new(nil).ok; end
  def initialize(count); @count=count; end
  def boxed; Maybe.new(nil).echo(@count); end
end"#,
        r#"class Maybe[T]
  def initialize: (T? x) -> void
  def ok: () -> bool
  def echo: (T x) -> T
end
class Use
  def self.run: () -> bool
  def initialize: (Integer count) -> void
  def boxed: () -> untyped
end"#,
        "nil.rb",
    ).unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert!(code.contains("Maybe::<serde_json::Value>::new(None).ok()"), "{code}");
    assert!(
        code.contains("Maybe::<serde_json::Value>::new(None).echo(serde_json::Value::from(self.count))"),
        "{code}"
    );
}

#[test]
fn rust_reports_constructor_helpers_that_require_an_instance() {
    let classes = parse_library_with_rbs(
        b"class Box\n def initialize(x); @x = convert(x); end\n def convert(x); previous; end\n def previous; @x; end\nend",
        "class Box[T]\n def initialize: (T x) -> void\n def convert: (T x) -> T\n def previous: () -> T\nend",
        "stateful.rb",
    ).unwrap();
    let error = rust::emit_library_classes(&classes).unwrap_err();
    assert!(
        error.contains("previous") && error.contains("initialize"),
        "{error}"
    );
}

#[test]
fn rust_empty_generic_literals_have_a_type_when_only_the_size_is_used() {
    let classes = parse_library_with_rbs(
        b"class Box\n def initialize(x); @x=x; end\n def value; @x; end\nend\nclass Consumer\n def self.run; Box.new([]).value.size; end\n def self.run_map; Box.new({}).value.size; end\n def self.nested; Box.new({\"x\" => []}).value.size; end\nend",
        "class Box[T]\n def initialize: (T x) -> void\n def value: () -> T\nend\nclass Consumer\n def self.run: () -> Integer\n def self.run_map: () -> Integer\n def self.nested: () -> Integer\nend",
        "empty.rb",
    ).unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert_eq!(
        code.matches("<Vec<serde_json::Value>>::new()").count(),
        2,
        "{code}"
    );
    assert!(code.contains("<std::collections::HashMap<"), "{code}");
}

#[test]
fn rust_library_only_project_provides_view_imports() {
    use roundhouse::project::{BuildTarget, target_files};
    let dir = box_app("library-only");
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let files = target_files(&app, &dir, BuildTarget::Rust).unwrap();
    for file in ["src/models/box.rs", "src/views/mod.rs"] {
        assert!(files.iter().any(|(name, _)| name.ends_with(file)), "{file}");
    }
}

#[test]
fn block_parameters_keep_the_constructed_receiver_arguments() {
    use roundhouse::expr::ExprNode;
    let classes = parse_library_with_rbs(
        br#"
class Holder
  def initialize(item)
    @item = item
  end
  def visit
    yield @item
  end
end
class Caller
  def self.probe
    Holder.new(42).visit { |item| item }
  end
end
"#,
        r#"
class Holder[T]
  def initialize: (T item) -> void
  def visit: () { (T) -> void } -> void
end
class Caller
  def self.probe: () -> void
end
"#,
        "visit.rb",
    )
    .unwrap();
    let ExprNode::Send {
        block: Some(block), ..
    } = &*classes[1].method_at(0).body.node
    else {
        panic!("expected visit block")
    };
    let ExprNode::Lambda { body, .. } = &*block.node else {
        panic!("expected lambda")
    };
    assert_eq!(body.ty, Some(Ty::Int));
}

#[test]
fn splats_do_not_bind_the_entire_array_as_one_argument() {
    for (param, signature) in [("value", "T value"), ("*items", "*T items")] {
        let src = format!(
            "class Holder\n def initialize({param})\n end\nend\nclass Use\n def self.run\n Holder.new(*[42])\n end\nend"
        );
        let sig = format!(
            "class Holder[T]\n def initialize: ({signature}) -> void\nend\nclass Use\n def self.run: () -> Holder\nend"
        );
        let classes = parse_library_with_rbs(src.as_bytes(), &sig, "splat.rb").unwrap();
        assert_eq!(
            print_ty(classes[1].method_at(0).body.ty.as_ref().unwrap()),
            "Holder",
            "{signature}"
        );
    }
}

#[test]
fn generic_mixed_arrays_use_the_same_value_boxing_as_other_arrays() {
    let source = std::str::from_utf8(SOURCE)
        .unwrap()
        .replace("[1, nil]", r#"[1, "two"]"#);
    let sig = SIG.replace("Array[Integer?]", "Array[untyped]");
    let classes = parse_library_with_rbs(source.as_bytes(), &sig, "mixed.rb").unwrap();
    let rs = rust::emit_library_classes(&classes).unwrap();
    let line = rs.lines().find(|line| line.contains("two")).unwrap();
    assert!(line.matches("Value::").count() >= 2, "{line}");
}

// Compile the exact emitted code with this crate's serde dependencies.
mod mixed_json {
    include!("support/rbs_generic_collections.inc");
}

#[test]
fn rust_collection_literals_require_serialize_only_for_boxed_parameters() {
    let source = br#"
class Mixed
  def initialize(item, other, keep); @item=item; @other=other; @keep=keep; end
  def with_int; [@item, 1]; end
  def pack(flag, x); [case flag when true then x else 1 end]; end
  def mapping; {"item" => @other, "count" => 1}; end
  def mixed_len(x); [x, 1].length; end
  def plain; [@keep]; end
end
"#;
    let sig = r#"
class Mixed[T,U,V,W]
  def initialize: (T item, U other, V keep) -> void
  def with_int: () -> Array[T | Integer]
  def pack: (bool flag, T x) -> untyped
  def mapping: () -> Hash[String, U | Integer]
  def mixed_len: (W x) -> Integer
  def plain: () -> Array[V]
end
"#;
    let classes = parse_library_with_rbs(source, sig, "mixed.rb").unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert_eq!(code.trim(), include_str!("support/rbs_generic_collections.inc").trim());

    #[derive(Clone)]
    struct LocalOnly;
    let mixed = mixed_json::Mixed::new(String::from("x"), true, LocalOnly);
    assert_eq!(mixed.with_int(), [serde_json::json!("x"), serde_json::json!(1)]);
    assert_eq!(mixed.pack(true, "y".to_string()), serde_json::json!(["y"]));
    assert_eq!(mixed.pack(false, "y".to_string()), serde_json::json!([1]));
    let values = mixed.mapping();
    assert_eq!(values["item"], true);
    assert_eq!(values["count"], 1);
    assert_eq!(mixed.mixed_len(false), 2);
    let _: Vec<LocalOnly> = mixed.plain();
}

#[test]
fn rust_collection_bounds_follow_branches_and_keyword_values() {
    // Each method boxes a different parameter. The typed keyword must stay unconstrained.
    let source = br#"
class Packet
  def initialize(item:, data:); @item=item; @data=data; end
end
class Sender
  def wrap(flag, x); [flag ? [x, 1] : [2]]; end
  def as_any(y); [y, 1]; end
  def pack(key, z); Packet.new(item: key, data: [z, 1]); end
end
"#;
    let sig = r#"
class Packet[K]
  def initialize: (item: K, data: untyped) -> void
end
class Sender[K,X,Y,Z]
  def wrap: (bool flag, X x) -> Array[Array[X | Integer]]
  def as_any: (Y y) -> untyped
  def pack: (K key, Z z) -> Packet[K]
end
"#;
    let case = std::str::from_utf8(source).unwrap()
        .replace("flag ? [x, 1] : [2]", "case flag when true then [x, 1] else [2] end")
        .replace("as_any(y); [y, 1]", "as_any(flag, y); [case flag when true then [y, 1] else [2] end]");
    let list = sig.replace("data: untyped", "data: Array[untyped]")
        .replace("as_any: (Y y)", "as_any: (bool flag, Y y)");
    for (ruby, rbs) in [(source.as_slice(), sig), (case.as_bytes(), list.as_str())] {
        let classes = parse_library_with_rbs(ruby, rbs, "sender.rb").unwrap();
        let code = rust::emit_library_classes(&classes).unwrap();
        assert!(code.contains("impl<K: Clone, X: Clone + serde::Serialize, Y: Clone + serde::Serialize, Z: Clone + serde::Serialize>"), "{code}");
        assert!(code.contains("vec![serde_json::Value::from(2_i64)]"), "{code}");
        assert!(code.contains("serde_json::Value::Array(vec![serde_json::to_value(&("), "{code}");
    }
}

// Compile the generated JSON-dependent methods with the test crate,
// as for the untyped application callers above.
mod tuple_json {
    include!("support/rbs_generic_tuple.inc");
}

const TUPLE_SOURCE: &[u8] = br#"
class LocalTuple
  def initialize(item); @item=item; end
  def tag(i, tag); x=@item[i]; tag; end
end
class TupleRead
  def optional(i); return @item[i]; end
  def initialize(item); @item=item; end
  def at(i); @item[i]; end
  def missing; @item[-3]; end
end
class TupleStore
  def initialize(item); @item=item; end
end
class NestedValue
  def initialize(value); @value=value; end
end
class NullableContainers
  def initialize(pair); @pair=pair; end
end
class WidenValues
  def nullable(xs,ys); NullableContainers.new([xs,ys]); end
end
class ResultOnly
  def empty; TupleRead.new([nil, "x"]); end
  def present(x); TupleRead.new([x, "x"]); end
end
class ConditionalValue
  def branch(flag,x); TupleRead.new([[flag ? x : 42], "a"]); end
  def mapping(flag,x); TupleRead.new([{"a"=>(flag ? x : 42)}, "a"]); end
  def logical(flag,x); TupleRead.new([[flag && x], "a"]); end
  def sequence(flag,x); TupleRead.new([[if flag; v=x; v; else; 42; end], "a"]); end
  def objects(xs); TupleRead.new([xs, "a"]); end
end
class TupleReturn
  def boxed(x); TupleRead.new([x, "x"]); end
  def inline_list(x); TupleRead.new([[x], "x"]); end
  def inline_map(x); TupleRead.new([{"a"=>x}, "x"]); end
  def nested(x); TupleRead.new([[{"a"=>x}, 42], "x"]); end
  def inner(x); TupleStore.new([[42,x]]); end
  def maybe(x); TupleRead.new([x, "x"]); end
  def mapping(x); TupleRead.new([x, "x"]); end
  def typed(x); TupleRead.new([x, "x"]); end
  def mixed(x); LocalTuple.new([x, "x"]); end
end
class TupleArrays
  def initialize(item); @item=item; end
end
class PairSink
  def initialize(a,b); @a=a; @b=b; end
end
class TupleSource
  def widen(xs); PairSink.new([xs,"a"], [xs,"b"]); end
  def list(xs); PairSink.new([xs,"a"], [["x"], "a"]); end
  def direct; PairSink.new(@pair, [["x"], "a"]); end
  def initialize(pair); @pair=pair; end
  def select(flag); TupleArrays.new([flag ? @pair : [["x"],"a"]]); end
end
class Sink
  def echo(value); value; end
end
module Shapes
  class Holder
    def initialize(item); @item=item; end
  end
end
class BoundCaller
  def wrap(x); Shapes::Holder.new([x, "x"]); end
  def forward(sink,x); sink.echo(x); end
  def recover(pair); TupleStore.new([pair]); end
end
class TupleMaker
  def self.assigned(sink); sink.echo((n = 42; [n, "x"])); end
  def self.mixed(pair); TupleArrays.new([pair,[["x"],"a"]]); end
  def self.variant(pair); TupleStore.new([[42,7], pair]); end
  def self.pick(pair); TupleStore.new([pair,[true,nil]]); end
end
"#;
const TUPLE_SIG: &str = r#"
class LocalTuple[T]
  def initialize: ([T, T] item) -> void
  def tag: (Integer i, untyped tag) -> untyped
end
class TupleRead[T]
  def optional: (Integer i) -> (T | String)?
  def initialize: ([T, String] item) -> void
  def at: (Integer i) -> untyped
  def missing: () -> untyped
end
class TupleStore[T,U]
  def initialize: (Array[[T,U?]] item) -> void
end
class NestedValue[T]
  def initialize: (T value) -> void
end
class NullableContainers[T]
  def initialize: ([Array[T], Hash[String,T]] pair) -> void
end
class WidenValues[U]
  def nullable: (Array[U] xs, Hash[String,U] ys) -> NullableContainers[U?]
end
class ResultOnly[U,V]
  def empty: () -> TupleRead[U?]
  def present: (V x) -> TupleRead[V?]
end
class ConditionalValue[A,B,C,D]
  def branch: (bool flag, A x) -> TupleRead[untyped]
  def mapping: (bool flag, B x) -> TupleRead[untyped]
  def logical: (bool flag, C x) -> TupleRead[untyped]
  def sequence: (bool flag, D x) -> TupleRead[untyped]
  def objects: (Hash[String,NestedValue[Integer]] xs) -> TupleRead[untyped]
end
class TupleReturn[U]
  def boxed: (NestedValue[U] x) -> TupleRead[untyped]
  def inline_list: (U x) -> TupleRead[untyped]
  def inline_map: (U x) -> TupleRead[untyped]
  def nested: (U x) -> TupleRead[untyped]
  def inner: (U? x) -> TupleStore[untyped,untyped]
  def maybe: (U? x) -> TupleRead[untyped]
  def mapping: (Hash[String,U] x) -> TupleRead[untyped]
  def typed: (U x) -> TupleRead[untyped]
  def mixed: (U x) -> LocalTuple[untyped]
end
class TupleArrays[T]
  def initialize: (Array[[Array[T], String]] item) -> void
end
class PairSink[T]
  def initialize: ([Array[T], String] a, [Array[T], String] b) -> void
end
class TupleSource[U]
  def widen: (Array[U] xs) -> PairSink[untyped]
  def list: (Array[U] xs) -> PairSink[untyped]
  def direct: () -> PairSink[untyped]
  def initialize: ([Array[U], String] pair) -> void
  def select: (bool flag) -> TupleArrays[untyped]
end
class Sink[T]
  def echo: (T value) -> T
end
module Shapes
  class Holder[T]
    def initialize: ([T, String] item) -> void
  end
end
class BoundCaller[A,B,C]
  def wrap: (A x) -> Shapes::Holder[untyped]
  def forward: (Sink[untyped] sink, B x) -> untyped
  def recover: (([Integer,C] | [String,C]) pair) -> TupleStore[untyped,C]
end
class TupleMaker
  def self.assigned: (Sink[[Integer, String]] sink) -> [Integer, String]
  def self.mixed: ([Array[Integer],String] pair) -> TupleArrays[untyped]
  def self.variant: (([Integer,Integer] | [String,Integer]) pair) -> TupleStore[untyped,Integer]
  def self.pick: ([Integer,Integer] pair) -> TupleStore[untyped,Integer]
end
"#;

#[test]
fn rust_dynamic_tuple_reads_and_nullable_slot_conversions_run() {
    let classes = parse_library_with_rbs(TUPLE_SOURCE, TUPLE_SIG, "read.rb").unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert_eq!(code.trim(), include_str!("support/rbs_generic_tuple.inc").trim());
    #[derive(Clone)]
    struct LocalOnly;
    let local = tuple_json::LocalTuple::new((LocalOnly, LocalOnly));
    assert_eq!(local.tag(0, 7.into()), 7);
    // Separate parameters ensure one conversion cannot mask a missing
    // Serialize bound for any of the other expression shapes.
    let values = tuple_json::WidenValues::<i64>::default();
    let pair = values.nullable(vec![7], std::collections::HashMap::from([("a".into(), 8)])).pair;
    assert_eq!(pair.0, vec![Some(7)]);
    assert_eq!(pair.1["a"], Some(8));
    let result = tuple_json::ResultOnly::<i64, i64>::default();
    assert_eq!(result.empty().item.0, None);
    assert_eq!(result.present(7).item.0, Some(7));
    let cond = tuple_json::ConditionalValue::<i64, i64, i64, i64>::default();
    for flag in [true, false] {
        let expected = if flag { 7 } else { 42 };
        assert_eq!(cond.branch(flag, 7).item.0[0], expected);
        assert_eq!(cond.mapping(flag, 7).item.0["a"], expected);
        assert_eq!(cond.sequence(flag, 7).item.0[0], expected);
        assert_eq!(cond.logical(flag, 7).item.0[0], if flag { 7.into() } else { serde_json::Value::Bool(false) });
    }
    let xs = std::collections::HashMap::from([("a".into(), tuple_json::NestedValue::new(8))]);
    assert_eq!(cond.objects(xs).item.0["a"]["value"], 8);
    let caller = tuple_json::TupleReturn::<i64>::default();
    assert_eq!(caller.boxed(tuple_json::NestedValue::new(8)).item.0["value"], 8);
    assert_eq!(caller.inline_list(7).item.0, serde_json::json!([7]));
    assert_eq!(caller.inline_map(7).item.0, serde_json::json!({"a": 7}));
    assert_eq!(caller.nested(7).item.0, serde_json::json!([{"a": 7}, 42]));
    assert_eq!(caller.inner(None).item[0].1, None);
    assert_eq!(caller.inner(Some(7)).item[0].1, Some(7.into()));
    assert!(caller.maybe(None).item.0.is_null());
    assert_eq!(caller.maybe(Some(3)).item.0, 3);
    assert_eq!(caller.mapping(std::collections::HashMap::from([("a".into(), 5)])).item.0["a"], 5);
    assert_eq!(caller.typed(42).item.0, 42);
    assert_eq!(caller.mixed(42).item.0, 42);
    let tuple = tuple_json::TupleRead::new((42_i64, "x".to_string()));
    assert_eq!(tuple.optional(0), Some(42.into()));
    assert_eq!(tuple.optional(2), None);
    assert_eq!(tuple.at(0), 42);
    assert_eq!(tuple.at(-2), 42);
    assert_eq!(tuple.at(-1), "x");
    assert_eq!(tuple.at(1), "x");
    assert!(tuple.at(2).is_null());
    assert!(tuple.at(-3).is_null());
    assert!(tuple.missing().is_null());
    let source = tuple_json::TupleSource::new((vec![7_i64], "a".into()));
    assert_eq!(source.list(vec![9]).a.0[0], 9);
    assert_eq!(source.direct().a.0[0], 7);
    assert_eq!(source.direct().b.0[0], "x");
    assert_eq!(source.select(true).item[0].0[0], 7);
    assert_eq!(source.select(false).item[0].0[0], "x");
    let caller = tuple_json::BoundCaller::<i64, i64, i64>::default();
    assert_eq!(caller.wrap(7).item.0, 7);
    assert_eq!(caller.forward(tuple_json::Sink::default(), 8), 8);
    assert_eq!(caller.recover(serde_json::json!(["x", 9])).item[0].1, Some(9));
    assert_eq!(tuple_json::TupleMaker::assigned(tuple_json::Sink::default()), (42, "x".into()));
    let arrays = tuple_json::TupleMaker::mixed((vec![42], "a".into()));
    assert_eq!(arrays.item[0].0[0], 42);
    assert_eq!(arrays.item[1].0[0], "x");
    let choice = tuple_json::TupleMaker::variant(serde_json::json!(["x", 5]));
    assert_eq!(choice.item[1], ("x".into(), Some(5)));
    let store = tuple_json::TupleMaker::pick((42, 7));
    assert_eq!(store.item[0], (42.into(), Some(7)));
    assert_eq!(store.item[1], (true.into(), None));
}

#[test]
fn tuple_inference_skips_divergent_arms_and_preserves_range_slices() {
    let source = br#"
class Holder
  def initialize(item); @item=item; end
end
class Reader
  def self.keep(flag, pair); Holder.new(flag ? pair : raise("stop")); end
  def self.slice(pair, range); pair[range]; end
end
"#;
    let sig = r#"
class Holder[T]
  def initialize: ([T, String] item) -> void
end
class Reader
  def self.keep: (bool flag, [Integer, String] pair) -> untyped
  def self.slice: ([Integer, Integer] pair, Range[Integer] range) -> untyped
end
"#;
    let classes = parse_library_with_rbs(source, sig, "read.rb").unwrap();
    let result = |i: usize| print_ty(classes[1].method_at(i).body.ty.as_ref().unwrap());
    assert_eq!(result(0), "Holder[Integer]");
    assert_eq!(result(1), "Array[Integer]?");
}

#[test]
fn rust_nested_tuple_bounds_only_cover_the_converted_parameter() {
    for (param, arg) in [
        ("[[T,V],String]", "choice"),
        ("[[[T,V],String], Integer]", "[choice, 5]"),
        ("Hash[String, [[T,V],String]]", r#"{"k" => choice}"#),
    ] {
        let value = arg.replace("choice", "(flag ? pair : other)");
        let source = format!(
            "class Holder\n def initialize(item); @item=item; end\nend\nclass Caller\n def pick(flag,pair,other); Holder.new({value}); end\nend"
        );
        let sig = format!(
            "class Holder[T,V]\n def initialize: ({param} item) -> void\nend\nclass Caller[U,V]\n def pick: (bool flag, [[U,V],String] pair, [[Integer,V],String] other) -> Holder[untyped,V]\nend"
        );
        let classes = parse_library_with_rbs(source.as_bytes(), &sig, "nested.rb").unwrap();
        let code = rust::emit_library_classes(&classes).unwrap();
        assert!(code.contains("impl<U: Clone + serde::Serialize, V: Clone> Caller<U, V>"), "{code}");
    }
}

#[test]
fn assigned_tuple_ivar_retains_the_unchanged_generic_slot() {
    let source = br#"
class Rows
  def initialize(item); @item=item; end
end
class Source
  def initialize(pair); @pair=pair; end
  def select(flag, keep); Rows.new([flag ? @pair : [[keep, "x"], "a"]]); end
end
"#;
    let sig = r#"
class Rows[A, B]
  def initialize: (Array[[[A, B], String]] item) -> void
end
class Source[U, V]
  def initialize: ([[U, V], String] pair) -> void
  def select: (bool flag, U keep) -> Rows[U, untyped]
end
"#;
    let classes = parse_library_with_rbs(source, sig, "keep.rb").unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert!(code.contains("impl<U: Clone, V: Clone + serde::Serialize> Source<U, V>"), "{code}");
    assert!(code.contains("Rows::<U, serde_json::Value>::new"), "{code}");
}

#[test]
fn rust_boxes_only_the_conflicting_tuple_slot() {
    for (param, arg) in [
        ("Array[[T, String]]", r#"[pair, [42, "a"]]"#),
        ("Hash[String, [T, String]]", r#"{"p"=>pair, "x"=>[42,"a"]}"#),
    ] {
        let ruby = format!(
            "class Holder\n def initialize(item); @item=item; end\nend\nclass Caller\n def self.pick(pair); Holder.new({arg}); end\nend"
        );
        let rbs = format!(
            "class Holder[T]\n def initialize: ({param} item) -> void\nend\nclass Caller\n def self.pick: ([String, String] pair) -> Holder[untyped]\nend"
        );
        let classes = parse_library_with_rbs(ruby.as_bytes(), &rbs, "mixed.rb").unwrap();
        let rs = rust::emit_library_classes(&classes).unwrap();
        assert!(rs.contains("(serde_json::Value::from(__rh_tuple.0), __rh_tuple.1)"), "{rs}");
        assert!(rs.contains("serde_json::Value::from(42_i64)"), "{rs}");
    }
}

#[test]
fn constructors_keep_class_values_and_tuple_components() {
    for (param, declaration, arg, expected) in [
        ("T", "", "Widget", "Class[Widget]"),
        ("[T, String]", "[Integer, String] pair", "pair", "Integer"),
        ("[T, String]", "", r#"[42, "x"]"#, "Integer"),
        ("[Integer, T]", "", r#"[42, "x"]"#, "String"),
        ("[T, String]?", "", r#"[42, "x"]"#, "Integer"),
        ("[String, [T, Integer]]", "", r#"["x", [true, 42]]"#, "bool"),
        ("Array[[T, String]]", "([Integer, String] | [String, String]) pair", r#"[[42, "a"], pair]"#, "untyped"),
        ("Array[[T, String]]", "([Integer, String] | [Integer, bool]) pair", r#"[[42, "a"], pair]"#, "Integer"),
        ("Array[[T, String]]", "[String, String] pair", r#"[pair, [42, "a"]]"#, "untyped"),
        ("Array[[T, String]]", "[Integer, String] pair", r#"[pair, [42, "a"]]"#, "Integer"),
        ("Hash[String, [T, String]]", "[String, String] pair", r#"{"p"=>pair, "x"=>[42,"a"]}"#, "untyped"),
        ("Array[[T, String]]", "", r#"[[42, "a"], [7, "b"]]"#, "Integer"),
        ("Hash[String, [T, String]]", "", r#"{"x"=>[42,"a"]}"#, "Integer"),
        ("[T, String]", "", "[42]", "untyped"),
        ("[T, T]", "", r#"[42, "x"]"#, "untyped"),
        (
            "{ value: T, name: String }",
            "{ name: String, value: Integer } pair",
            "pair",
            "Integer",
        ),
    ] {
        let args = if declaration.is_empty() { "" } else { "pair" };
        let ruby = format!(
            "class Holder\n def initialize(item)\n end\nend\nclass Use\n def self.run({args})\n Holder.new({arg})\n end\nend"
        );
        let rbs = format!(
            "class Holder[T]\n def initialize: ({param} item) -> void\nend\nclass Use\n def self.run: ({declaration}) -> Holder\nend"
        );
        let classes = parse_library_with_rbs(ruby.as_bytes(), &rbs, "argument.rb").unwrap();
        assert_eq!(
            print_ty(classes[1].method_at(0).body.ty.as_ref().unwrap()),
            format!("Holder[{expected}]")
        );
    }
}

#[test]
fn inherited_factories_keep_the_receiver_and_class_storage_is_nilable() {
    let source = br#"
class Box
  def initialize(item)
    @memo = item
  end
  def memo
    @memo
  end
  def self.set
    @memo = "x"
  end
  def self.read
    @memo
  end
  def self.make
    new(42)
  end
end
class Child < Box
  def child_only
    7
  end
end
class Use
  def self.run
    Child.make.child_only
  end
  def self.inherited_memo
    Child.make.memo
  end
end
"#;
    let sig = r#"
class Box[T]
  @memo: T
  def initialize: (T item) -> void
  def memo: () -> T
  def self.set: () -> String
  def self.read: () -> String?
  def self.make: () -> instance
end
class Child < Box[Integer]
  def child_only: () -> Integer
end
class Use
  def self.run: () -> Integer
  def self.inherited_memo: () -> untyped
end
"#;
    let classes = parse_library_with_rbs(source, sig, "factory.rb").unwrap();
    let body = |name: &str| {
        classes[0]
            .methods()
            .find(|m| m.name.as_str() == name)
            .unwrap()
            .body
            .ty
            .as_ref()
            .unwrap()
    };
    assert_eq!(body("make"), &Ty::SelfInstance);
    let factory = parse_library_with_rbs(
        SOURCE,
        &SIG.replace("-> Box[String]", "-> instance"),
        "box.rb",
    )
    .unwrap();
    assert!(
        rust::emit_library_classes(&factory)
            .unwrap()
            .contains("fn text() -> Box<String>")
    );
    assert!(
        kotlin::emit_library_class_result(&factory[0])
            .unwrap()
            .contains("fun text(): Box<String>")
    );
    assert_eq!(print_ty(body("read")), "String?");
    assert_eq!(classes[2].method_at(0).body.ty, Some(Ty::Int));
    assert_eq!(classes[2].method_at(1).body.ty, Some(Ty::Untyped));
}

#[test]
fn rust_rejects_nil_checks_after_writing_an_unconstrained_parameter() {
    for (writer, sig) in [
        ("def put(x); @x=x; end", "def put: (T x) -> void"),
        ("def put(x,h,k); x=h[k]; return if x.nil?; @x=x; end",
         "def put: (T? x, Hash[String,T] h, String k) -> void"),
        ("def put(x,items); items.each { |x| @x=x }; end", "def put: (Integer? x, Array[T] items) -> void"),
    ] {
        let classes = parse_library_with_rbs(
            format!("class Slot\n def initialize; @x=nil; end\n {writer}\n def choose(d); @x.nil? ? d : @x; end\nend").as_bytes(),
            &format!("class Slot[T]\n @x: T?\n def initialize: () -> void\n {sig}\n def choose: (T d) -> T\nend"),
            "slot.rb",
        ).unwrap();
        let error = rust::emit_library_classes(&classes).unwrap_err();
        assert!(error.contains("@x.nil?") && error.contains("T?"), "{writer}: {error}");
    }
}

#[test]
fn rust_detects_nullable_reassignment_at_the_write() {
    for body in [
        "x=y; @x=x",
        "x=x.nil? ? y : x; @x=x",
        "[1].each { x=y }; return if x.nil?; @x=x",
        "(x=y; return if x.nil?; self).put(x)",
    ] {
        let classes = parse_library_with_rbs(
            format!("class Slot\n def initialize; @x=nil; end\n def put(v); @x=v; end\n def relay(x,y); {body}; end\n def missing; @x.nil?; end\nend").as_bytes(),
            "class Slot[T]\n @x: T?\n def initialize: () -> void\n def put: (T? v) -> void\n def relay: (T? x, T y) -> void\n def missing: () -> bool\nend",
            "slot.rb",
        ).unwrap();
        let error = rust::emit_library_classes(&classes).unwrap_err();
        assert!(error.contains("reassign nullable parameter x"), "{body}: {error}");
    }
}

#[test]
fn rust_rejects_wrapping_a_bare_parameter_before_a_nullable_writer_guard() {
    for (source, signature) in [
        ("def relay(x); put(x); end\nend", "def relay: (T x) -> void\nend"),
        ("end\nclass Caller\n def initialize(s); @s=s; end\n def relay(x); @s.put(x); end\nend",
         "end\nclass Caller[T]\n def initialize: (Slot[T] s) -> void\n def relay: (T x) -> void\nend"),
    ] {
        let classes = parse_library_with_rbs(
            format!("class Slot\n def initialize; @x=nil; end\n def put(v); return if v.nil?; @x=v; end\n def choose(d); @x.nil? ? d : @x; end\n {source}").as_bytes(),
            &format!("class Slot[T]\n @x: T?\n def initialize: () -> void\n def put: (T? v) -> void\n def choose: (T d) -> T\n {signature}"),
            "slot.rb",
        ).unwrap();
        let error = rust::emit_library_classes(&classes).unwrap_err();
        assert!(error.contains("Slot#put") && error.contains("T?"), "{error}");
    }
}

#[test]
fn rust_checks_nullable_generic_constructor_and_keyword_arguments() {
    for (call, method) in [("Slot.new(x).missing", "new"), ("s.test(v: x)", "test")] {
        let classes = parse_library_with_rbs(
            format!("class Slot\n def initialize(v); @v=v; end\n def missing; @v.nil?; end\n def test(v:); v.nil?; end\nend\nclass Caller\n def relay(x,s); {call}; end\nend").as_bytes(),
            "class Slot[T]\n def initialize: (T? v) -> void\n def missing: () -> bool\n def test: (v: T?) -> bool\nend\nclass Caller[T]\n def relay: (T x, Slot[T] s) -> bool\nend",
            "slot.rb",
        ).unwrap();
        let error = rust::emit_library_classes(&classes).unwrap_err();
        assert!(error.contains(&format!("Slot#{method}")) && error.contains("T?"), "{error}");
    }
}

#[test]
fn generic_factory_cannot_pass_a_class_ivar_to_new() {
    let classes = parse_library_with_rbs(
        b"class Slot\n def initialize(x); @x=x; end\n def self.load; self.new(@saved); end\nend",
        "class Slot[T]\n @x: T\n self.@saved: String\n def initialize: (T x) -> void\n def self.load: () -> Slot[String]\nend",
        "slot.rb",
    ).unwrap();
    assert!(rust::emit_library_classes(&classes).unwrap_err().contains("Slot.load uses a class instance variable"));
    let (_, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        kotlin::emit_library_class_result(&classes[0]).unwrap()
    });
    assert!(format!("{diagnostics:?}").contains("generic class storage"));
}

#[test]
fn generic_class_storage_never_aliases_an_instance_field() {
    let classes = parse_library_with_rbs(
        b"class Slot\n def initialize(x); @x=x; end\n def self.save(x); @x=x; end\n def self.last; @x; end\nend",
        "class Slot[T]\n @x: T\n self.@x: String?\n def initialize: (T x) -> void\n def self.save: (String x) -> void\n def self.last: () -> String?\nend",
        "slot.rb",
    ).unwrap();
    assert!(rust::emit_library_classes(&classes).unwrap_err().contains("class instance variable"));
    let (_, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        kotlin::emit_library_class_result(&classes[0]).unwrap()
    });
    assert!(format!("{diagnostics:?}").contains("generic class storage"));
}

#[test]
fn receiver_sides_with_the_same_name_retain_their_own_signatures() {
    let source = b"class Box\n def value\n @value\n end\n def self.value\n 1\n end\nend";
    let sig = "class Box[T]\n def value: () -> T\n def self.value: () -> Integer\nend";
    let dir = box_app("receiver-sides");
    std::fs::write(dir.join("lib/box.rb"), source).unwrap();
    std::fs::write(dir.join("sig/box.rbs"), sig).unwrap();
    let app = roundhouse::ingest::ingest_app(&dir).unwrap();
    let signature = &app.rbs_signatures[&ClassId("Box".into())][&Symbol::from("value")];
    assert!(matches!(signature, Ty::Fn(sig) if matches!(sig.ret.as_ref(), Ty::TypeParam { .. })));
    let classes = parse_library_with_rbs(source, sig, "box.rb").unwrap();
    let class = &classes[0];
    assert!(
        matches!(&class.method_at(0).signature, Some(Ty::Fn(sig)) if matches!(sig.ret.as_ref(), Ty::TypeParam { .. }))
    );
    assert!(matches!(&class.method_at(1).signature, Some(Ty::Fn(sig)) if *sig.ret == Ty::Int));
}

#[test]
fn rust_does_not_apply_arguments_to_an_erased_class() {
    let classes = parse_library_with_rbs(
        b"class Wrapper\n def initialize(item); @item = item; end\nend\nclass Use\n def self.make; Wrapper.new(42); end\nend",
        "class Wrapper[out T]\n def initialize: (T item) -> void\nend\nclass Use\n def self.make: () -> Wrapper[Integer]\nend",
        "wrapper.rb",
    ).unwrap();
    let code = rust::emit_library_classes(&classes).unwrap();
    assert!(code.contains("fn make() -> Wrapper {"), "{code}");
    // An external declaration has no generic Rust implementation here.
    let caller_only = rust::emit_library_classes(&classes[1..]).unwrap();
    assert!(
        caller_only.contains("fn make() -> Wrapper {"),
        "{caller_only}"
    );
}

#[test]
fn an_ivar_alone_does_not_leak_a_free_parameter_into_an_erased_class() {
    let classes = parse_library_with_rbs(
        b"class Slot\n def initialize(x); @value=x; end\nend",
        "class Slot[T]\n @value: T?\n def initialize: (untyped x) -> void\nend",
        "slot.rb",
    )
    .unwrap();
    let rust = rust::emit_library_classes(&classes).unwrap();
    let kotlin = kotlin::emit_library_class_result(&classes[0]).unwrap();
    assert!(rust.contains("pub value: serde_json::Value"), "{rust}");
    assert!(kotlin.contains("var value: Any?"), "{kotlin}");
}

#[test]
fn generic_keys_borrow_even_when_missing_values_are_json_null() {
    let cache = parse_library_with_rbs(
        b"class Cache\n def initialize(data); @data = data; end\n def lookup(key); @data[key]; end\nend",
        "class Cache[K]\n def initialize: (Hash[K, untyped] data) -> void\n def lookup: (K key) -> untyped\nend",
        "cache.rb",
    ).unwrap();
    let code = rust::emit_library_classes(&cache).unwrap();
    assert!(
        code.contains(".get(&key).cloned().unwrap_or(serde_json::Value::Null)"),
        "{code}"
    );
}

#[test]
fn generic_defaults_require_only_the_elements_they_construct() {
    for (field, allowed) in [
        ("[T, String]", false),
        ("[String, [T, Integer]]", false),
        ("Box[T]", false),
        ("[String, Box[T]]", false),
        ("Box[Array[T]]", true),
        ("Box[T]?", true),
        ("[Array[T], T?]", true),
        ("Hash[String, T]", true),
    ] {
        let classes = parse_library_with_rbs(
            b"class Box\n def initialize(item); @item=item; end\nend\nclass Slot\n def initialize; end\n def store(item); @item = item; end\nend",
            &format!("class Box[T]\n def initialize: (T item) -> void\nend\nclass Slot[T]\n def initialize: () -> void\n def store: ({field} item) -> void\nend"),
            "slot.rb",
        ).unwrap();
        let result = rust::emit_library_classes(&classes);
        if allowed {
            assert!(result.is_ok(), "{field}: {result:?}");
        } else {
            assert!(result.unwrap_err().contains("@item"), "{field}");
        }
    }
}

#[test]
fn a_rigid_parameter_has_no_implicit_default() {
    let classes = parse_library_with_rbs(
        b"class Slot\n def initialize\n end\n def store(item)\n @item = item\n end\nend",
        "class Slot[T]\n def initialize: () -> void\n def store: (T item) -> void\nend",
        "slot.rb",
    )
    .unwrap();
    let (_, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        kotlin::emit_library_class_result(&classes[0]).unwrap()
    });
    assert!(format!("{diagnostics:?}").contains("uninitialized generic property"));
    let error = rust::emit_library_classes(&classes).unwrap_err();
    assert!(error.contains("@item"), "{error}");
}

#[test]
fn parameterized_class_objects_are_distinct_from_instances() {
    let classes = parse_library_with_rbs(
        b"class Box\n def initialize(x); @x=x; end\nend\nclass Use\n def self.run; Box.new(Box.new(42).class); end\nend",
        "class Box[T]\n def initialize: (T x) -> void\nend\nclass Use\n def self.run: () -> Box\nend",
        "class_object.rb",
    ).unwrap();
    assert_eq!(print_ty(classes[1].method_at(0).body.ty.as_ref().unwrap()), "Box[Class[Box[Integer]]]");
    let overridden = parse_library_with_rbs(
        b"class Box\n def initialize(x); @x=x; end\n def class; self; end\nend\nclass Use\n def self.run; Box.new(Box.new(42).class); end\nend",
        "class Box[T]\n def initialize: (T x) -> void\n def class: () -> Box[T]\nend\nclass Use\n def self.run: () -> Box\nend",
        "overridden_class.rb",
    ).unwrap();
    assert_eq!(print_ty(overridden[1].method_at(0).body.ty.as_ref().unwrap()), "Box[Box[Integer]]");
}

#[test]
fn raw_generic_references_use_the_emitted_arity() {
    let dir = box_app("raw-signature");
    std::fs::write(dir.join("lib/peer.rb"), r#"
class Peer
  def initialize(x); @x=x; end
  def pass(other); other; end
  def self.via(other); new(Helper.via(other)); end
  def reuse(other); other; end
  def self.reuse(peer, other); new(peer.reuse(other)); end
  def self.double_wrap(box); new(wrap(box)); end
  def self.wrap(box); new(box); end
  def value; @x; end
end
class Helper
  def initialize(item); @item=item; end
  def self.via(other); other; end
end
"#).unwrap();
    std::fs::write(dir.join("sig/peer.rbs"), r#"
class Peer[U]
  def initialize: (U x) -> void
  def pass: (Box other) -> Box
  def self.via: (Peer other) -> instance
  def reuse: (Peer other) -> Peer
  def self.reuse: (Peer[Integer] peer, Peer other) -> instance
  def self.double_wrap: (Box box) -> instance
  def self.wrap: (Box box) -> instance
  def value: () -> U
end
class Helper[V]
  def initialize: (V item) -> void
  def self.via: (Peer other) -> Peer
end
"#).unwrap();
    for sub in ["app/models", "db"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::write(dir.join("db/schema.rb"), "ActiveRecord::Schema.define do\n create_table :articles do |t|\n t.string :title\n end\nend\n").unwrap();
    std::fs::write(dir.join("app/models/article.rb"), r#"
class Article < ActiveRecord::Base
  def self.wrapped; Peer.wrap(Box.new(42)); end
  def self.twice; Peer.double_wrap(Box.new(42)); end
  def self.reused; Peer.reuse(Peer.new(1), Peer.new(2)); end
  def self.delegated; Peer.via(Peer.new(2)); end
  def self.nested; Peer.wrap(Box.new(42)).value.value; end
end
"#).unwrap();
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    use roundhouse::project::{BuildTarget, target_files};
    for (target, path, expected, model, caller, read) in [
        (BuildTarget::Rust, "/peer.rs", "other: Box<serde_json::Value>) -> Box<serde_json::Value>",
            "/article.rs", "fn wrapped() -> Peer<Box<serde_json::Value>>", "fn nested() -> serde_json::Value"),
        (BuildTarget::Kotlin, "/Peer.kt", "other: Box<*>): Box<*>",
            "/Article.kt", "fun wrapped(): Peer<Box<*>>", ".value().value()"),
    ] {
        let files = target_files(&app, &dir, target).unwrap();
        let body = &files.iter().find(|f| f.0.ends_with(path)).unwrap().1;
        assert!(body.contains(expected), "{body}");
        let calls = &files.iter().find(|f| f.0.ends_with(model)).unwrap().1;
        assert!(calls.contains(caller) && calls.contains(read), "{calls}");
        let twice = if path.ends_with(".rs") {
            "fn twice() -> Peer<Peer<Box<serde_json::Value>>>"
        } else {
            "fun twice(): Peer<Peer<Box<*>>>"
        };
        assert!(calls.contains(twice), "{calls}");
        let reused = if path.ends_with(".rs") {
            "fn reused() -> Peer<Peer<serde_json::Value>>"
        } else {
            "fun reused(): Peer<Peer<*>>"
        };
        assert!(calls.contains(reused) && calls.contains(&reused.replace("reused", "delegated")), "{calls}");
    }
}

#[test]
fn generic_library_rust_module_collisions_are_reported() {
    let dir = box_app("generic-collision");
    for (path, text) in [("lib/box.rb", std::str::from_utf8(SOURCE).unwrap()), ("sig/box.rbs", SIG)] {
        let class = text.split_once("class Consumer").unwrap().0;
        std::fs::write(dir.join(path), format!("{}\nmodule Admin\n{}\nend", class.replace("Box", "AdminNote"), class.replace("Box", "Note"))).unwrap();
    }
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    use roundhouse::project::{BuildTarget, target_files};
    let error = target_files(&app, &dir, BuildTarget::Rust).unwrap_err();
    assert!(error.contains("admin_note.rs") && error.contains("Admin::Note"), "{error}");
}

#[test]
fn generic_reopenings_emit_one_class_with_the_last_definition_on_each_receiver() {
    use roundhouse::project::{BuildTarget, target_files};

    let dir = box_app("generic-reopenings");
    std::fs::write(dir.join("lib/box.rb"), r#"
class Box
  def initialize(item); @item = item; end
  def version; 13; end
  def self.version; 99; end
  def self.value; "label"; end
end
class Box
  def value; @item; end
end
class Box
  def version; 42; end
end
"#).unwrap();
    std::fs::write(dir.join("sig/box.rbs"), r#"
class Box[T]
  @item: T
  def initialize: (T item) -> void
  def value: () -> T
  def self.value: () -> String
  def version: () -> Integer
  def self.version: () -> Integer
end
"#).unwrap();
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    for (target, path, constructor, getter, version) in [
        (BuildTarget::Rust, "/box.rs", "fn new(item: T)", "fn value(&self) -> T", "fn version("),
        (BuildTarget::Kotlin, "/Box.kt", "class Box<T>(item: T)", "fun value(): T", "fun version()"),
    ] {
        let (files, diagnostics) =
            roundhouse::emit::diagnostics::scope(|| target_files(&app, &dir, target).unwrap());
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let mut emitted = files.iter().filter(|(name, _)| name.ends_with(path));
        let (_, code) = emitted.next().unwrap();
        assert!(emitted.next().is_none(), "multiple outputs for {path}");
        for expected in [constructor, getter, version, "42", "99"] {
            assert!(code.contains(expected), "{path} lacks {expected}: {code}");
        }
        assert!(!code.contains("13"), "overridden method in {path}: {code}");
        if path.ends_with(".rs") {
            assert!(code.contains("fn class_value() -> String") && code.contains(".to_string()"), "{code}");
        } else {
            assert!(code.contains("fun value(): String"), "{code}");
        }
    }
}

include!("support/rbs_generic_analysis_review.inc");
include!("support/rbs_generic_call_review.inc");
include!("support/rbs_generic_kotlin_review.inc");

#[test]
fn rust_optional_generic_result_observes_nil_and_preserves_owned_labels() {
    let classes = parse_library_with_rbs(
        br#"class Maybe
  def initialize(item); @item = item; end
  def optional(x); x; end
  def self.label; "box"; end
end
class Check
  def self.empty; Maybe.new(nil).optional(nil).nil?; end
  def self.present; Maybe.new(1).optional(1).nil?; end
end"#,
        "class Maybe[T]\n @item: T\n def initialize: (T item) -> void\n def optional: (T x) -> T?\n def self.label: () -> String\nend\nclass Check\n def self.empty: () -> bool\n def self.present: () -> bool\nend",
        "maybe.rb",
    ).unwrap();
    let mut rs = rust::emit_library_classes(&classes).unwrap();
    rs.push_str(r#"
fn main() {
    assert_eq!(Maybe::label(), "box");
    assert!(Check::empty());
    assert!(!Check::present());
}
"#);
    let dir = scratch::dir("rust-generic-nil");
    std::fs::write(dir.join("main.rs"), rs).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}

#[test]
fn rust_inner_test_class_shadows_an_app_class_with_type_parameters() {
    use roundhouse::project::{BuildTarget, target_files};
    let dir = box_app("inner-box");
    std::fs::create_dir_all(dir.join("test/models")).unwrap();
    std::fs::write(dir.join("test/models/article_test.rb"), r#"
class ArticleTest < ActiveSupport::TestCase
  class Box
    def initialize(item); @item = item; end
    def value; @item; end
    def self.build; Box.new(1); end
  end
  def test_local_box
    assert_equal 1, Box.build.value
  end
end
"#).unwrap();
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let files = target_files(&app, &dir, BuildTarget::Rust).unwrap();
    assert!(files.iter().any(|(path, code)| path.ends_with("/models/box.rs") && code.contains("struct Box<T>")));
    let (_, test) = files.iter().find(|(path, _)| path.ends_with("/tests/article.rs")).unwrap();
    assert!(test.contains("struct Box {") && test.contains("fn build() -> Box {"), "{test}");
}

mod packed_json {
    include!("support/rbs_generic_packed.inc");
}

#[test]
fn rust_boxing_keeps_json_null_and_stringifies_only_the_key() {
    let classes = parse_library_with_rbs(
        br#"class Packed
  def initialize(key, items, other); @key = key; @items = items; @other = other; end
  def pack(key, value); [{key => value}, 1]; end
end
class Builder
  def self.build; Packed.new(7, [1, nil], "x"); end
end"#,
        r#"class Packed[K, V]
  @key: K
  @items: Array[V]
  @other: V
  def initialize: (K key, Array[V] items, V other) -> void
  def pack: (K key, V value) -> Array[Hash[K, V] | Integer]
end
class Builder
  def self.build: () -> Packed[Integer, untyped]
end"#,
        "packed.rb",
    ).unwrap();
    let rs = rust::emit_library_classes(&classes).unwrap();
    assert_eq!(rs.trim(), include_str!("support/rbs_generic_packed.inc").trim());
    let packed = packed_json::Builder::build();
    assert_eq!(packed.items, [serde_json::json!(1), serde_json::Value::Null]);
    assert_eq!(packed.pack(7, serde_json::json!("ok"))[0], serde_json::json!({"7": "ok"}));
}

#[test]
fn generic_body_dispatches_through_the_bound_without_erasing_the_parameter() {
    use roundhouse::expr::ExprNode;
    let classes = parse_library_with_rbs(
        br#"
class Entry
  def self.key; "class"; end
  def key; 42; end
  def self.only; "class"; end
  def value; @value; end
  def with_key; yield "text"; end
end
class Index
  def key_for(item); item.key; end
  def copy(item); item.dup; end
  def missing(item); item.only; end
  def reflective(item); item.send(:only); end
  def value(item); item.value; end
  def optional(item); item.try(:value); end
  def block(item); item.with_key { |k| k }; end
end
"#,
        r#"
class Entry[A]
  @value: A
  def self.key: () -> String
  def key: () -> Integer
  def self.only: () -> String
  def value: () -> A
  def with_key: () { (String) -> String } -> String
end
class Index[T < Entry]
  def key_for: (T item) -> Integer
  def copy: (T item) -> T
  def missing: (T item) -> untyped
  def reflective: (T item) -> untyped
  def value: (T item) -> untyped
  def optional: (T item) -> untyped
  def block: (T item) -> String
end
"#,
        "index.rb",
    ).unwrap();
    let index = classes.iter().find(|c| c.name.0.as_str() == "Index").unwrap();
    let body = |name: &str| &index.methods().find(|m| m.name.as_str() == name).unwrap().body;
    for (name, expected) in [
        ("key_for", "Integer"), ("copy", "T"), ("missing", "untyped"),
        ("reflective", "untyped"), ("value", "untyped"), ("optional", "untyped?"),
    ] {
        assert_eq!(print_ty(body(name).ty.as_ref().unwrap()), expected, "{name}");
    }
    let ExprNode::Send { block: Some(block), .. } = &*body("block").node else { panic!() };
    let ExprNode::Lambda { body, .. } = &*block.node else { panic!() };
    assert_eq!(body.ty, Some(Ty::Str));
}

#[test]
fn upper_bounds_follow_the_parameter_position_and_lexical_namespace() {
    let source = br#"
module Catalog
  class Entry
    def key; 42; end
  end
  class Lookup
    def key_for(item); item.key; end
    def copy(item); item.clone; end
  end
end
class Entry
  def key; "top"; end
end
"#;
    let sig = r#"
module Catalog
  class Entry
    def key: () -> Integer
  end
  class Lookup[U, T < Entry]
    def key_for: (T item) -> Integer
    def copy: (T item) -> T
  end
end
class Entry
  def key: () -> String
end
"#;
    let classes = parse_library_with_rbs(source, sig, "catalog.rb").unwrap();
    let lookup = classes
        .iter()
        .find(|c| c.name.0.as_str() == "Catalog::Lookup")
        .unwrap();
    assert_eq!(
        lookup.class_params().unwrap().upper_bounds,
        [None, Some(ClassId("Catalog::Entry".into()))]
    );
    assert_eq!(lookup.method_at(0).body.ty, Some(Ty::Int));
    assert!(matches!(&lookup.method_at(1).body.ty,
        Some(Ty::TypeParam { binder, index: 1 }) if binder.owner == lookup.name));
}

#[test]
fn compound_bounds_stay_gradual_and_unbounded_binders_round_trip() {
    for decl in ["T < Array[String]", "out T", "T < A, A < Entry", "A < Entry, T < A", "T"] {
        let rbs = format!("class Holder[{decl}]\n  @value: T\nend\n");
        let ivars = parse_app_ivars(&rbs).unwrap();
        let actual = &ivars[&ClassId("Holder".into())][&Symbol::from("value")];
        if decl != "T" {
            assert_eq!(actual, &Ty::Untyped, "{decl}");
        } else {
            let encoded = serde_json::to_string(actual).unwrap();
            assert!(!encoded.contains("upper_bounds"), "{encoded}");
            assert_eq!(serde_json::from_str::<Ty>(&encoded).unwrap(), *actual);
        }
    }
}

#[test]
fn bounded_parameters_use_the_same_instance_types_as_concrete_rbs_signatures() {
    let classes = parse_library_with_rbs(
        br#"
class Entry
  def dup; "copy"; end
  def freeze; "frozen"; end
  def itself; "itself"; end
  def tap; "tap"; end
end
module Catalog
  class Lookup
    def copy(item); item.dup; end
    def parity(n); n.even?; end
    def lower(s); s.downcase; end
    def frozen(item); item.freeze; end
    def identity(item); item.itself; end
    def tapped(item); item.tap { |x| x }; end
  end
end
"#,
        r#"
class Entry
  def dup: () -> String
  def freeze: () -> String
  def itself: () -> String
  def tap: () { (Entry) -> untyped } -> String
end
module Catalog
  class Lookup[T < ::Entry, N < Integer, S < String]
    def copy: (T item) -> String
    def parity: (N n) -> bool
    def lower: (S s) -> String
    def frozen: (T item) -> String
    def identity: (T item) -> String
    def tapped: (T item) -> String
  end
end
"#,
        "lookup.rb",
    ).unwrap();
    let lookup = classes.iter().find(|c| c.name.0.as_str() == "Catalog::Lookup").unwrap();
    assert_eq!(lookup.method_at(0).body.ty, Some(Ty::Str));
    assert_eq!(lookup.method_at(1).body.ty, Some(Ty::Bool));
    for method in lookup.methods().skip(2) {
        assert_eq!(method.body.ty, Some(Ty::Str), "{}", method.name.as_str());
    }
}

#[test]
fn bounded_reflection_uses_instance_methods_and_keeps_self() {
    let classes = parse_library_with_rbs(
        br#"
class Entry
  def again; self; end
end
class Factory
  def new; 42; end
end
class Caller
  def dynamic(item, name); item.send(name); end
  def public_call(item, name); item.public_send(name); end
  def missing(item); item.new; end
  def indirect(item); item.send(:new); end
  def declared(factory); factory.new; end
  def construct; Entry.new; end
end
"#,
        r#"
class Entry
  def again: () -> self
end
class Factory
  def new: () -> Integer
end
class Caller[T < Entry, U < Factory]
  def dynamic: (T item, Symbol name) -> untyped
  def public_call: (T item, Symbol name) -> untyped
  def missing: (T item) -> untyped
  def indirect: (T item) -> untyped
  def declared: (U factory) -> untyped
  def construct: () -> untyped
end
"#,
        "caller.rb",
    ).unwrap();
    let caller = classes.iter().find(|c| c.name.0.as_str() == "Caller").unwrap();
    let types: Vec<_> = caller.methods().map(|m| print_ty(m.body.ty.as_ref().unwrap())).collect();
    assert_eq!(types, ["T", "T", "untyped", "untyped", "Integer", "Entry"]);
}

#[test]
fn bounded_self_returns_keep_the_parameter_but_named_returns_do_not() {
    let classes = parse_library_with_rbs(
        br#"
class Entry
  def dup; self; end
  def as_entry; self; end
end
class Index
  def copy(item); item.dup; end
  def widen(item); item.as_entry; end
  def present_item(item); item.presence; end
  def observe(item); item.tap { |x| x }; end
  def via_send(item); item.send(:dup); end
end
"#,
        r#"
class Entry
  def dup: () -> self
  def as_entry: () -> Entry
end
class Index[T < Entry]
  def copy: (T item) -> T
  def widen: (T item) -> Entry
  def present_item: (T item) -> T?
  def observe: (T item) -> T
  def via_send: (T item) -> T
end
"#,
        "index.rb",
    ).unwrap();
    let index = classes.iter().find(|c| c.name.0.as_str() == "Index").unwrap();
    assert!(matches!(&index.method_at(0).body.ty,
        Some(Ty::TypeParam { binder, index: 0 }) if binder.owner == index.name));
    for (i, expected) in [(1, "Entry"), (2, "T?"), (3, "T"), (4, "T")] {
        let method = index.method_at(i);
        assert_eq!(print_ty(method.body.ty.as_ref().unwrap()), expected, "{}", method.name.as_str());
    }
}

#[test]
fn backends_without_class_generics_keep_bounded_signatures_gradual() {
    use roundhouse::emit::{crystal, csharp, diagnostics, go, python, swift};
    let emit_all = |decl: &str| {
        let classes = parse_library_with_rbs(
            br##"class Holder
  attr_accessor :name
  def identity(item); item; end
  def other(x); x; end
  def text(item); "val=#{item}"; end
  def stub; nil; end
  def set_name(item); self.name = item; nil; end
end"##,
            &format!("class Holder[{decl}]
  @name: String?
  def name: () -> String?
  def name=: (String? x) -> String?
  def identity: (T item) -> T
  def other: (U x) -> U
  def text: (T item) -> String
  def stub: () -> T
  def set_name: (T item) -> void
end"),
            "holder.rb",
        ).unwrap();
        let class = &classes[0];
        let (output, errors) = diagnostics::scope(|| [
            go::emit_library_class(class).unwrap(),
            python::emit_library_class(class).unwrap(),
            crystal::emit_library_class(class).unwrap(),
            csharp::emit_library_class_result(class).unwrap(),
            swift::emit_library_class_result(class).unwrap(),
        ]);
        assert!(errors.is_empty(), "{errors:?}");
        output
    };
    // Compound bounds still take the original untyped path for both parameters.
    let gradual = emit_all("T < Array[String], U");
    assert!(gradual[0].contains("Identity(item interface{}) interface{}"));
    assert!(gradual[1].contains("ruby_to_s(item)"));
    assert!(gradual[3].contains("Convert.ToString(item)"));
    assert!(gradual[4].contains("return nil"));
    assert_eq!(emit_all("T < String, U"), gradual);
}

#[test]
fn rust_bounded_operations_require_traits_only_on_the_used_parameters() {
    let classes = parse_library_with_rbs(
        br##"
class Label
  def text(item, other); item.to_s; end
  def optional(item); item.to_s; end
  def format_item(item); "val=#{item}"; end
  def format_optional(item); "val=#{item}"; end
  def same(a, b); a == b; end
  def different(a, b); a != b; end
end
"##,
        r#"
class Label[T < String, U < Object, V < String, W < String, X < String, E < Object, F < Object]
  def text: (T item, U other) -> String
  def optional: (V? item) -> String
  def format_item: (W item) -> String
  def format_optional: (X? item) -> String
  def same: (E a, E b) -> bool
  def different: (F a, F b) -> bool
end
"#,
        "label.rb",
    ).unwrap();
    let mut rs = rust::emit_library_classes(&classes).unwrap();
    rs.push_str(r#"
fn main() {
    #[derive(Clone, Default)]
    struct Opaque;
    #[derive(Clone, Default, PartialEq)]
    struct Key(i64);
    // Give each operation a distinct slot so one use cannot mask a
    // missing trait on another. Opaque supports neither formatting nor equality.
    let label = Label::<String, Opaque, String, String, String, Key, Key>::default();
    assert_eq!(label.text("abc".into(), Opaque), "abc");
    assert_eq!(label.optional(None), "");
    assert_eq!(label.optional(Some("abc".into())), "abc");
    assert_eq!(label.format_item("abc".into()), "val=abc");
    assert_eq!(label.format_optional(None), "val=");
    assert_eq!(label.format_optional(Some("abc".into())), "val=abc");
    assert!(label.same(Key(3), Key(3)));
    assert!(label.different(Key(3), Key(4)));
}
"#);
    let dir = scratch::dir("bounded-string");
    std::fs::write(dir.join("main.rs"), rs).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}

#[test]
fn rust_bounded_comparisons_and_indexed_interpolation_use_rendered_types() {
    let classes = parse_library_with_rbs(
        br##"
class Cmp
  def same(a, b); a == b; end
end
class Mixed
  def same(a, b); a == b; end
end
class Peers
  def scalar(a, b); a == b; end
  def mixed(a, b); a == b; end
  def unlike(a, b); a != b; end
  def optional(a, b); a == b; end
  def forwarded(cmp, a, b); cmp.same(a, b); end
end
class Selection
  def choose(a, b, flag)
    x = flag ? a[0] : a[1]
    y = flag ? b[0] : b[1]
    x == y
  end
  def previous(a, b, items)
    a = items[a == b ? 0 : 1]
    a == items[0]
  end
  def replace(a, b, items, flag)
    a = items[0] if flag
    a == b
  end
  def optional(a, b, items, flag)
    if flag; a = items[0]; else; a = items[1]; end
    a != b
  end
  def reset(a, items, flag)
    a = items[0]
    a = items[1] if flag
    items[1] == a
  end
  def stored(value); value; end
  def from_call(value, items, flag)
    x = flag ? stored(value) : items[0]
    x == items[1]
  end
  def change(a, items, others, flag)
    a = items[0]
    a = others[0] if flag
    a == others[0]
  end
  def mixed(a, b, left, right, flag)
    x = flag ? left : a[0]
    y = flag ? right : b[0]
    x == y
  end
end
class Copied
  def same(a, b); x = a; y = b; x == y; end
  def different(a, b); x = a; x != b; end
  def indexed(a, b); x = a[0]; y = b[0]; x == y; end
  def shadow(items, b, plain); x = plain[0]; items.map { |x| x == b }; end
end
class Saved
  def left(items, b); a = items[0]; a == b; end
  def right(a, items); b = items[0]; a != b; end
  def both(items, others); a = items[0]; b = others[0]; a == b; end
end
class Direction
  def arrays(a, b); a == b; end
  def element(items, b); items[0] == b; end
  def forwarded(cmp, a, b); cmp.same(a, b); end
end
class Siblings
  def same(a, b); a == b; end
  def text(item); "#{item}"; end
  def local(seed, items)
    item = seed
    items.each { |item| "#{item}" }
    "#{item}"
  end
  def shadow(item, items)
    items.each { |item| "#{item}" }
    "#{item}"
  end
end
class Checks
  def arrays(a, b); a == b; end
  def element(items, b); items[0] == b; end
  def forwarded(cmp, a, b); cmp.same(a, b); end
  def mixed(a, b); a == b; end
  def different(a, b); a != b; end
  def indexed(items); "x=#{items[0]}"; end
  def saved(items); item = items[0]; "x=#{item}"; end
  def reset(item, items); item = items[0]; "#{item}"; end
  def branch(items, flag); "#{flag ? items[0] : items[1]}"; end
  def maybe(items, flag); "#{flag ? items[0] : items[1]}"; end
  def contains(items, needle)
    found = false
    items.each { |item| found = true if item == needle }
    found
  end
  def different_item(items, needle); items.find { |item| item != needle }; end
  def nullable(items); "x=#{items[0]}"; end
  def saved_nullable(items); item = items[0]; "x=#{item}"; end
  def unused(item); item; end
end
"##,
        r#"
class Cmp[V < Object]
  def same: (V a, V b) -> bool
end
class Mixed[L < String, R < String]
  def same: (L a, R b) -> bool
end
class Peers[A < String, B, C < String, D < Object, E < String, F < String, G < String, H < String, X < String, Y < String]
  def scalar: (X? a, Y? b) -> bool
  def mixed: (A a, B b) -> bool
  def unlike: (C a, D b) -> bool
  def optional: (Array[E?] a, Array[F?] b) -> bool
  def forwarded: (Mixed[Array[G?], Array[H?]] cmp, Array[G?] a, Array[H?] b) -> bool
end
class Selection[L < String, R < String, A < String, B < String, U < String, V < String, X < String, Y < String, M < String, N < String]
  def choose: (Array[L] a, Array[R] b, bool flag) -> bool
  def previous: (A? a, B? b, Array[A] items) -> bool
  def replace: (U? a, V? b, Array[U] items, bool flag) -> bool
  def optional: (X? a, Y? b, Array[X?] items, bool flag) -> bool
  def reset: (A? a, Array[A] items, bool flag) -> bool
  def stored: (A value) -> A
  def from_call: (A value, Array[A] items, bool flag) -> bool
  def change: (A? a, Array[A] items, Array[A?] others, bool flag) -> bool
  def mixed: (Array[M] a, Array[N] b, M left, N right, bool flag) -> bool
end
class Copied[L < String, R < String, A < String, B < String, X < String, Y < String, U < String, V < String]
  def same: (L? a, R? b) -> bool
  def different: (A? a, B? b) -> bool
  def indexed: (Array[X?] a, Array[Y?] b) -> bool
  def shadow: (Array[U?] items, V? b, Array[U] plain) -> Array[bool]
end
class Saved[A < String, B < String, C < String, D < String, E < String, F < String]
  def left: (Array[A] items, B b) -> bool
  def right: (C a, Array[D] items) -> bool
  def both: (Array[E] items, Array[F] others) -> bool
end
class Direction[A < String, B < String, C < String, D < String, E < String, F < String]
  def arrays: (Array[A] a, Array[B] b) -> bool
  def element: (Array[C] items, D b) -> bool
  def forwarded: (Mixed[Array[E], Array[F]] cmp, Array[E] a, Array[F] b) -> bool
end
class Siblings[T < String, U, V, W]
  def same: (U a, U b) -> bool
  def text: (V item) -> String
  def local: (T? seed, Array[T] items) -> String
  def shadow: (T item, Array[T?] items) -> String
end
class Checks[A < Object, B < Object, L < String, R < String, T < String, U < Object, V < Object, W < String]
  def arrays: (Array[A] a, Array[A] b) -> bool
  def element: (Array[V] items, V b) -> bool
  def forwarded: (Cmp[Array[B]] cmp, Array[B] a, Array[B] b) -> bool
  def mixed: (L a, R b) -> bool
  def different: (L a, R b) -> bool
  def indexed: (Array[T] items) -> String
  def saved: (Array[T] items) -> String
  def reset: (T? item, Array[T] items) -> String
  def branch: (Array[T] items, bool flag) -> String
  def maybe: (Array[W?] items, bool flag) -> String
  def contains: (Array[T] items, T? needle) -> bool
  def different_item: (Array[T] items, T? needle) -> T?
  def nullable: (Array[W?] items) -> String
  def saved_nullable: (Array[W?] items) -> String
  def unused: (U item) -> U
end
"#,
        "checks.rb",
    ).unwrap();
    let mut rs = rust::emit_library_classes(&classes).unwrap();
    rs.push_str(r#"
#[derive(Clone, Default)]
struct Left(i64);
#[derive(Clone, Default)]
struct Right(i64);
impl PartialEq<Right> for Left {
    fn eq(&self, rhs: &Right) -> bool { self.0 == rhs.0 }
}
#[derive(Clone, Default)]
struct Opaque;
fn main() {
    let checks = Checks::<i64, i64, Left, Right, String, Opaque, i64, String>::default();
    assert!(checks.arrays(vec![1], vec![1]));
    assert!(checks.element(vec![1], 1));
    assert!(!checks.forwarded(Cmp::default(), vec![1], vec![2]));
    // Neither operand supports self-comparison or the reverse direction.
    assert!(checks.mixed(Left(1), Right(1)));
    assert!(checks.different(Left(1), Right(2)));
    assert_eq!(checks.indexed(vec!["ok".into()]), "x=ok");
    assert_eq!(checks.saved(vec!["ok".into()]), "x=ok");
    assert_eq!(checks.reset(None, vec!["ok".into()]), "ok");
    assert_eq!(checks.branch(vec!["a".into(), "b".into()], true), "a");
    assert_eq!(checks.branch(vec!["a".into(), "b".into()], false), "b");
    assert_eq!(checks.maybe(vec![None, Some("b".into())], true), "");
    assert_eq!(checks.maybe(vec![None, Some("b".into())], false), "b");
    assert!(checks.contains(vec!["a".into()], Some("a".into())));
    assert!(!checks.contains(vec!["a".into()], None));
    assert_eq!(checks.different_item(vec!["a".into(), "b".into()], Some("a".into())), Some("b".into()));
    assert_eq!(checks.different_item(vec!["a".into()], None), Some("a".into()));
    assert_eq!(checks.nullable(vec![None]), "x=");
    assert_eq!(checks.saved_nullable(vec![Some("ok".into())]), "x=ok");
    checks.unused(Opaque);
    // Keep each pair independent so one comparison cannot supply another's bound.
    let peers = Peers::<Left, Right, Left, Right, String, String, String, String, String, String>::default();
    assert!(peers.scalar(None, None));
    assert!(!peers.scalar(None, Some("ok".into())));
    assert!(peers.mixed(Left(1), Right(1)));
    assert!(peers.unlike(Left(1), Right(2)));
    assert!(peers.optional(vec![None, Some("a".into())], vec![None, Some("a".into())]));
    assert!(!peers.optional(vec![None], vec![Some("a".into())]));
    assert!(peers.forwarded(Mixed::default(), vec![None], vec![None]));
    let selection = Selection::<Left, Right, String, String, String, String, String, String, Left, Right>::default();
    assert!(selection.choose(vec![Left(1), Left(2)], vec![Right(1), Right(3)], true));
    assert!(!selection.choose(vec![Left(1), Left(2)], vec![Right(1), Right(3)], false));
    assert!(selection.previous(None, None, vec!["a".into(), "b".into()]));
    assert!(!selection.previous(None, Some("b".into()), vec!["a".into(), "b".into()]));
    assert!(selection.replace(None, Some("x".into()), vec!["x".into()], true));
    assert!(!selection.replace(None, Some("x".into()), vec![], false));
    assert!(!selection.optional(Some("x".into()), None, vec![None, Some("x".into())], true));
    assert!(selection.optional(None, None, vec![None, Some("x".into())], false));
    assert!(selection.reset(None, vec!["a".into(), "b".into()], true));
    assert!(!selection.reset(None, vec!["a".into(), "b".into()], false));
    assert!(selection.mixed(vec![], vec![], Left(1), Right(1), true));
    assert!(selection.from_call("b".into(), vec!["a".into(), "b".into()], true));
    assert!(!selection.from_call("b".into(), vec!["a".into(), "b".into()], false));
    assert!(selection.change(None, vec!["a".into()], vec![None], true));
    assert!(!selection.change(None, vec!["a".into()], vec![None], false));
    let copied = Copied::<String, String, String, String, String, String, String, String>::default();
    assert_eq!(copied.shadow(vec![None, Some("a".into())], None, vec!["x".into()]), vec![true, false]);
    assert!(copied.same(None, None));
    assert!(copied.same(Some("a".into()), Some("a".into())));
    assert!(!copied.same(Some("a".into()), None));
    assert!(copied.different(None, Some("a".into())));
    assert!(!copied.different(None, None));
    assert!(copied.indexed(vec![None], vec![None]));
    assert!(!copied.indexed(vec![None], vec![Some("a".into())]));
    let saved = Saved::<Left, Right, Left, Right, Left, Right>::default();
    assert!(saved.left(vec![Left(1)], Right(1)));
    assert!(saved.right(Left(1), vec![Right(2)]));
    assert!(!saved.both(vec![Left(1)], vec![Right(2)]));
    let direction = Direction::<Left, Right, Left, Right, Left, Right>::default();
    assert!(direction.arrays(vec![Left(1)], vec![Right(1)]));
    assert!(!direction.element(vec![Left(1)], Right(2)));
    assert!(direction.forwarded(Mixed::default(), vec![Left(1)], vec![Right(1)]));
    let siblings = Siblings::<String, i64, String, Opaque>::default();
    assert!(siblings.same(1, 1));
    assert_eq!(siblings.local(None, vec!["inner".into()]), "");
    assert_eq!(siblings.local(Some("outer".into()), vec!["inner".into()]), "outer");
    assert_eq!(siblings.text("text".into()), "text");
    assert_eq!(siblings.shadow("outer".into(), vec![None, Some("inner".into())]), "outer");
}
"#);
    let dir = scratch::dir("bounded-comparisons");
    std::fs::write(dir.join("main.rs"), rs).unwrap();
    run(Command::new("rustc").current_dir(&dir).args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}
