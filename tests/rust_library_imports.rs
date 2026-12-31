use roundhouse::{emit::rust, runtime_src::parse_library_with_rbs};
use std::process::Command;

#[path = "support/scratch.rs"]
mod scratch;

#[test]
fn preserve_an_imported_type_and_nullable_reads_in_a_generic_class() {
    let source = br##"
class Shelf
  def initialize(source)
    @source = source
    @count = nil
  end
  def set_count(n); @count = n; nil; end
  def label; "count=#{@count}"; end
  def copy(items); items.dup; end
  def at(items, i); items[i]; end
end
"##;
    let imports = "class Source[T]\n  def read: () -> Array[T]\nend\n";
    let rbs = r##"
class Shelf[T]
  @count: Integer?
  def initialize: (Source[T] source) -> void
  def set_count: (Integer n) -> void
  def label: () -> String
  def copy: (Array[T] items) -> Array[T]
  def at: (Array[T] items, Integer i) -> T?
end
"##;
    let classes = parse_library_with_rbs(source, &format!("{imports}{rbs}"), "shelf.rb").unwrap();
    let mut rs = rust::emit_library_classes_with_imports(&classes, imports).unwrap();
    assert!(!rs.contains("struct Source"));
    let ambiguous = format!("{imports}module Nested\n{imports}end\n");
    assert!(
        rust::emit_library_classes_with_imports(&classes, &ambiguous)
            .unwrap_err()
            .contains("ambiguous generic import")
    );
    rs.push_str(
        r#"
#[derive(Clone,Default)]
pub struct Source<T>(Vec<T>);
fn main(){
    let mut shelf = Shelf::new(Source(vec![String::from("a")]));
    assert_eq!(shelf.label(),"count=");
    shelf.set_count(4);
    assert_eq!(shelf.label(),"count=4");
    let items = shelf.copy(shelf.source.0.clone());
    assert_eq!(shelf.at(items.clone(), -1).as_deref(),Some("a"));
    assert_eq!(shelf.at(items.clone(),1),None);
    assert_eq!(shelf.at(items,i64::MIN),None);
    assert_eq!(shelf.at(vec![],0),None);
}
"#,
    );
    let dir = scratch::dir("generic-import");
    std::fs::write(dir.join("main.rs"), &rs).unwrap();
    let output = Command::new("rustc")
        .current_dir(&dir)
        .args(["--edition=2024", "main.rs", "-o", "run"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{rs}\n{}", String::from_utf8_lossy(&output.stderr));
    assert!(Command::new(dir.join("run")).status().unwrap().success());
}
