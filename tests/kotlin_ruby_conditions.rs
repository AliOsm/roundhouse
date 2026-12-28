use roundhouse::emit::kotlin;
use roundhouse::runtime_src::parse_library_with_rbs;
use std::process::Command;

#[path = "support/scratch.rs"]
mod scratch;

fn generated() -> String {
    let classes = parse_library_with_rbs(
        br#"
class Marker
  def initialize(value)
    @value = value
  end
  def select(flag)
    value = 9
    if flag
      @value
    else
      value
    end
  end
end
"#,
        r#"
class Marker
  @value: Integer
  def initialize: (Integer value) -> void
  def select: (untyped flag) -> Integer
end
"#,
        "marker.rb",
    )
    .unwrap();
    kotlin::emit_library_class_result(&classes[0]).unwrap()
}

#[test]
fn dynamic_argument_uses_ruby_truth_and_local_does_not_hide_field() {
    let code = generated();
    assert!(code.contains("flag != null && flag != false"), "{code}");
    assert!(code.contains("this.value"), "{code}");
}

#[test]
#[ignore = "requires kotlinc and java"]
fn kotlin_conditions_run() {
    let dir = scratch::dir("kotlin-conditions");
    let mut code = generated();
    code.push_str(
        r#"
fun main() {
    val marker = Marker(7L)
    check(marker.select(null) == 9L)
    check(marker.select(false) == 9L)
    check(marker.select(true) == 7L)
    check(marker.select(0L) == 7L)
    check(marker.select("") == 7L)
}
"#,
    );
    std::fs::write(dir.join("Main.kt"), &code).unwrap();
    for (tool, args) in [
        (
            "kotlinc",
            &["Main.kt", "-include-runtime", "-d", "probe.jar"][..],
        ),
        ("java", &["-jar", "probe.jar"][..]),
    ] {
        let out = Command::new(tool)
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{code}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
