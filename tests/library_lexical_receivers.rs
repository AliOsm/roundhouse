use roundhouse::{rbs::print_ty, runtime_src::parse_library_with_rbs};

#[test]
fn runtime_class_receiver_uses_its_lexical_namespace() {
    let source = br#"
module A
  class Rows
    def self.names
      []
    end
    def entries
      Rows.names
    end
  end
end
class Rows
  def self.names
    0
  end
end
"#;
    let sig = r#"
module A
  class Rows
    def self.names: () -> Array[String]
    def entries: () -> Array[String]
  end
end
class Rows
  def self.names: () -> Integer
end
"#;
    let classes = parse_library_with_rbs(source, sig, "rows.rb").unwrap();
    let entries = classes
        .iter()
        .flat_map(|class| &class.methods)
        .find(|method| method.name.as_str() == "entries")
        .unwrap();
    assert_eq!(print_ty(entries.body.ty.as_ref().unwrap()), "Array[String]");
}

#[test]
fn compact_declaration_uses_top_level_receiver() {
    let source = br#"
class A::Rows
    def self.names
      []
    end
    def entries
      Rows.names
    end
end
class Rows
  def self.names
    0
  end
end
"#;
    let sig = r#"
module A
  class Rows
    def self.names: () -> Array[String]
    def entries: () -> Array[String]
  end
end
class Rows
  def self.names: () -> Integer
end
"#;
    let classes = parse_library_with_rbs(source, sig, "rows.rb").unwrap();
    let entries = classes
        .iter()
        .flat_map(|class| &class.methods)
        .find(|method| method.name.as_str() == "entries")
        .unwrap();
    assert_eq!(print_ty(entries.body.ty.as_ref().unwrap()), "Integer");
}
