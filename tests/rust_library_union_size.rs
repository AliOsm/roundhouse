use roundhouse::emit::rust::emit_runtime_module;
use roundhouse::runtime_src::parse_library_with_rbs;
use serde_json::json;

#[path = "../runtime/rust/param_value.rs"]
mod param_value;

#[test]
fn size_and_empty_on_container_unions_use_the_value_representation() {
    let source = br#"
class Fields
  def self.count_items(value)
    value.length
  end
  def self.width(value)
    value.size
  end
  def self.guarded(value)
    value.is_a?(Array) ? value.length : value.size
  end
  def self.blank(value)
    value.empty?
  end
end
"#;
    let rbs = r#"
class Fields
  def self.count_items: (String | Array[untyped] value) -> Integer
  def self.width: (String | Array[Integer] | Hash[String, Integer] value) -> Integer
  def self.guarded: (String | Array[untyped] value) -> Integer
  def self.blank: (Array[String] | Hash[String, String] value) -> bool
end
"#;
    let classes = parse_library_with_rbs(source, rbs, "fields.rb").unwrap();
    let rs = emit_runtime_module(&classes[0].methods().cloned().collect::<Vec<_>>()).unwrap();
    assert_eq!(rs.matches("crate::param_value::length(").count(), 4, "{rs}");
    assert!(rs.contains("crate::param_value::is_empty("), "{rs}");
}

#[test]
fn count_characters_and_container_entries() {
    for (input, size) in [
        (json!("é🥳"), 2),
        (json!([null, false, 1]), 3),
        (json!({"n": 0}), 1),
        (json!(""), 0),
        (json!([]), 0),
        (json!({}), 0),
    ] {
        assert_eq!(param_value::length(&input), size);
        assert_eq!(param_value::is_empty(&input), size == 0);
    }
}
