//! active_hash's classes of rows (`ingest::active_hash`).

use super::active_hash_app::{TEST, app};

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
            "a file with ERB",
            "class Genre < ActiveYaml::Base\n  set_root_path \"db/rows\"\nend\n",
        ),
        (
            "several files",
            "class Genre < ActiveYaml::Base\n  use_multiple_files\n  set_filenames \"a\", \"b\"\nend\n",
        ),
    ] {
        let errors = app()
            .write("app/models/genre.rb", class)
            .write("db/rows/genres.yml", "- id: 1\n  days: <%= 1 + 1 %>\n")
            .write(
                "app/models/report.rb",
                "class Report\n  def self.names = Genre.all.map { |genre| genre.id }\nend\n",
            )
            .check_errors();
        assert!(
            errors
                .iter()
                .any(|e| e.contains("active_hash's `Genre` not read")),
            "{why}: {errors:#?}"
        );
    }
}

#[test]
fn a_method_the_rows_lack_is_reported() {
    for call in ["Genre.create(id: 9)", "Genre.delete_all"] {
        let errors = app()
            .write(
                "app/models/report.rb",
                &format!("class Report\n  def self.run = {call}\nend\n"),
            )
            .check_errors();
        assert!(
            errors.iter().any(|e| e.contains("report.rb")),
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
