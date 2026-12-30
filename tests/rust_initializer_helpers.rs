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
    let skipped = Bucket::new(Owner(9), -2);
    assert_eq!((skipped.snapshot, skipped.count), (-1, -1));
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
