//! active_hash's classes of rows (`ingest::active_hash`).

use super::active_hash_app::{LOCK, TEST, app};

#[test]
fn rows_answer_as_the_gems_do() {
    app().run_test(TEST).assert_passes();
}

/// What the rows are is not known as the app is read, so what asks for them is reported.
#[test]
fn a_class_not_read_is_reported() {
    for (why, class) in [
        (
            "rows worked out",
            "class Genre < ActiveHash::Base\n  self.data = (1..3).map { |n| { id: n } }\nend\n",
        ),
        (
            "a key that names no method",
            "class Genre < ActiveHash::Base\n  self.data = [{ id: 1, \"two words\" => 2 }]\nend\n",
        ),
        (
            "two rows of an id",
            "class Genre < ActiveHash::Base\n  self.data = [{ id: 1 }, { id: 1 }]\nend\n",
        ),
        (
            "an id as a number and as text",
            "class Genre < ActiveHash::Base\n  self.data = [{ id: 1 }, { id: \"1\" }]\nend\n",
        ),
        (
            "a local of the class's body",
            "class Genre < ActiveHash::Base\n  name = \"Novel\"\n  self.data = [{ id: 1, name: name }]\nend\n",
        ),
        (
            "text with a line's end in it",
            "class Genre < ActiveHash::Base\n  self.data = [{ id: 1, name: \"No\nvel\" }]\nend\n",
        ),
        (
            "a file with ERB",
            "class Genre < ActiveYaml::Base\n  set_root_path \"db/rows\"\nend\n",
        ),
        (
            "several files",
            "class Genre < ActiveYaml::Base\n  use_multiple_files\n  set_filenames \"a\", \"b\"\nend\n",
        ),
    ] {
        let tree = [
            ("db/schema.rb", "ActiveRecord::Schema.define do\nend\n"),
            ("Gemfile.lock", LOCK),
            ("app/models/genre.rb", class),
            ("db/rows/genres.yml", "- id: 1\n  days: <%= 1 + 1 %>\n"),
        ];
        let tree = tree
            .iter()
            .map(|(path, text)| (path.into(), text.as_bytes().to_vec()))
            .collect();
        let refused = match roundhouse::ingest::ingest_app_from_tree(tree) {
            Ok(_) => "nothing".into(),
            Err(e) => e.to_string(),
        };
        assert!(
            refused.contains("active_hash's `Genre` not read"),
            "{why}: {refused}"
        );
    }
}

#[test]
fn a_method_the_rows_lack_is_reported() {
    for (method, call) in [
        ("create", "Genre.create(id: 9)"),
        ("delete_all", "Genre.delete_all"),
    ] {
        let errors = app()
            .write(
                "app/models/report.rb",
                &format!("class Report\n  def self.run = {call}\nend\n"),
            )
            .check_errors();
        assert!(
            errors
                .iter()
                .any(|e| e.contains(&format!("no known method `{method}` on Genre"))),
            "{call}: {errors:#?}"
        );
    }
}

/// Another gem's class of the name, where the lockfile has no active_hash.
#[test]
fn without_the_gem_the_class_is_left() {
    let errors = app()
        .write("Gemfile.lock", "GEM\n  specs:\n\nDEPENDENCIES\n")
        .check_errors();
    assert!(
        errors.iter().any(|e| e.contains("ActiveHash")),
        "{errors:#?}"
    );
}
