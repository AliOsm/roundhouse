use roundhouse::{analyze::mutates_self, emit::rust, runtime_src::parse_library_with_rbs};
use std::process::Command;

#[path = "support/scratch.rs"]
mod scratch;

#[test]
fn helpers_observe_the_same_receiver_throughout_initialize() {
    let source = br#"
class Bucket
  def initialize(owner, instance)
    @owner = owner
    @count = instance
    step
    @snapshot = @count
    advance
  end

  def step; advance; end
  def __rh_initialize; 17; end

  def advance
    @count = @count + 1
    nil
  end
end
"#;
    let rbs = r#"
class Bucket[T]
  @owner: T
  @count: Integer
  @snapshot: Integer
  def initialize: (T owner, Integer instance) -> void
  def step: () -> void
  def __rh_initialize: () -> Integer
  def advance: () -> void
end
"#;
    let mut classes = parse_library_with_rbs(source, rbs, "bucket.rb").unwrap();
    mutates_self::propagate(&mut classes);
    let mut rs = rust::emit_library_classes(&classes).unwrap();
    rs.push_str(
        r#"
#[derive(Clone)]
struct Owner(i64);
fn main() {
    let bucket = Bucket::new(Owner(7), 10);
    assert_eq!(bucket.owner.0, 7);
    assert_eq!(bucket.snapshot, 11);
    assert_eq!(bucket.count, 12);
    assert_eq!(bucket.__rh_initialize(), 17);
}
"#,
    );
    let dir = scratch::dir("rust-initializer-helpers");
    std::fs::write(dir.join("main.rs"), &rs).unwrap();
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
