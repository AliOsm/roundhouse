use roundhouse::{emit::rust, runtime_src::parse_library_with_rbs};
use std::process::Command;

#[path = "support/scratch.rs"]
mod scratch;

#[test]
fn jumps_in_each_and_while_target_their_enclosing_ruby_constructs() {
    let source = br#"
module Scan
  def self.search(values)
    values.each do |value|
      next if value == 0
      return value if value > 5
      break if value < 0
    end
    0
  end
  def self.count(n)
    i = 0
    total = 0
    while i < n
      i += 1
      next if i == 2
      break if i > 5
      total += i
    end
    total
  end
end
"#;
    let rbs = r#"
module Scan
  def self.search: (Array[Integer] values) -> Integer
  def self.count: (Integer n) -> Integer
end
"#;
    let classes = parse_library_with_rbs(source, rbs, "scan.rb").unwrap();
    let mut rs = rust::emit_runtime_module(&classes[0].methods).unwrap();
    rs.push_str(
        r#"
fn main() {
    assert_eq!(search(vec![0, 3, 7, 9]), 7);
    assert_eq!(search(vec![0, -1, 8]), 0);
    assert_eq!(count(4), 8);
    assert_eq!(count(9), 13);
}
"#,
    );
    let dir = scratch::dir("rust-loop-control");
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
