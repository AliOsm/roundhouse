//! Keep the application inputs and their recorded answers executable against Rails.
//! The optional Rust comparison in support/shared_relation_matrix uses the same fixtures.
#[path = "support/prerequisite.rs"]
mod prerequisite;

#[test]
fn relation_examples_match_rails() {
    let mut command = std::process::Command::new("ruby");
    command.arg(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/support/shared_relation_matrix/oracle.rb"
    ));
    let Some(output) = prerequisite::output_of(&mut command) else {
        return;
    };
    if output.status.code() == Some(77) {
        prerequisite::missing("Rails oracle with activerecord and sqlite3 >= 2.9");
        return;
    }
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        "77 cases, 188 inputs"
    );
}
