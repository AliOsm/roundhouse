#[test]
fn class_factories_type_attached_blocks_without_changing_their_result() {
    use roundhouse::expr::ExprNode;
    let classes = parse_library_with_rbs(
        br#"
class Box
  def initialize(item); @item = item; end
  def self.make; new(1) { 42.to_s }; end
  def self.inherited_factory; self.new(1) { 42.to_s }; end
end
"#,
        r#"
class Box[T]
  @item: T
  def initialize: (T item) -> void
  def self.make: () -> Box[Integer]
  def self.inherited_factory: () -> instance
end
"#,
        "factory.rb",
    )
    .unwrap();
    for name in ["make", "inherited_factory"] {
        let method = classes[0]
            .methods()
            .find(|m| m.name.as_str() == name)
            .unwrap();
        let ExprNode::Send {
            block: Some(block), ..
        } = &*method.body.node
        else {
            panic!("expected a block on {name}'s constructor")
        };
        let ExprNode::Lambda { body, .. } = &*block.node else {
            panic!("expected a literal block")
        };
        assert_eq!(body.ty, Some(Ty::Str));
        assert!(matches!(&block.ty, Some(Ty::Fn(sig)) if *sig.ret == Ty::Str));
        if name == "make" {
            assert_eq!(print_ty(method.body.ty.as_ref().unwrap()), "Box[Integer]");
        } else {
            assert_eq!(method.body.ty, Some(Ty::SelfInstance));
        }
    }
}

#[test]
fn literal_tuple_indexes_lose_their_slot_after_mutation() {
    let classes = parse_library_with_rbs(
        br#"
class Pairer
  def pair; [1, "x"]; end
  def run; t = pair; t.reverse!; t[0].upcase; end
  def branch(flag); t = pair; t.reverse! if flag; t[0]; end
  def multi; t = pair; t[0], y = "y", 2; t[0]; end
  def write; t = pair; t[0] = "y"; t[0].upcase; end
  def repeated(n)
    t = pair
    while n > 0
      t.reverse!
      n -= 1
    end
    t[0]
  end
  def before_flip(rows); rows.map { |t| n = t[0]; t.reverse!; n }; end
  def shadow(t, rows); rows.each { |t| t.clear }; t[0]; end
  def capture(t, rows); rows.each { |row| t.reverse! }; t[0]; end
  def unchanged; t = pair; t.reverse; t[0]; end
  def rebound; t = pair; t.reverse!; t = pair; t[0]; end
end
"#,
        r#"
class Pairer
  def pair: () -> [Integer, String]
  def run: () -> String
  def branch: (bool flag) -> (Integer | String | nil)
  def multi: () -> (Integer | String | nil)
  def write: () -> String
  def repeated: (Integer n) -> (Integer | String | nil)
  def before_flip: (Array[[Integer, String]] rows) -> Array[Integer]
  def shadow: ([Integer, String] t, Array[Array[Integer]] rows) -> Integer
  def capture: ([Integer, String] t, Array[Array[Integer]] rows) -> (Integer | String | nil)
  def unchanged: () -> Integer
  def rebound: () -> Integer
end
"#,
        "pairer.rb",
    )
    .unwrap();
    let result = |name: &str| {
        classes[0]
            .methods()
            .find(|m| m.name.as_str() == name)
            .unwrap()
            .body
            .ty
            .as_ref()
            .unwrap()
    };
    assert_eq!(result("run"), &Ty::Str);
    assert!(matches!(result("branch"), Ty::Union { .. }));
    assert_eq!(result("multi"), result("branch"));
    assert_eq!(result("write"), &Ty::Str);
    assert_eq!(result("repeated"), result("branch"));
    assert!(matches!(result("before_flip"), Ty::Array { elem } if **elem == Ty::Int));
    assert_eq!(result("shadow"), &Ty::Int);
    assert_eq!(result("capture"), result("branch"));
    assert_eq!(result("unchanged"), &Ty::Int);
    assert_eq!(result("rebound"), &Ty::Int);
}
