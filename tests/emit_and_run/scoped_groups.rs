use super::scoped_groups_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_scope_keeps_the_groups_and_a_record_tells_its_changes() {
    app().run_test(TEST).assert_passes();
}

fn asked(target: BuildTarget, call: &str) -> Vec<String> {
    let model =
        format!("class Loan < ApplicationRecord\n  def self.asked\n    {call}\n  end\nend\n");
    app()
        .write("app/models/loan.rb", &model)
        .write(TEST, "")
        .emit(target)
        .1
}

#[test]
fn strict_targets_report_the_new_id() {
    let errors = asked(BuildTarget::Rust, "Loan.new.saved_change_to_id");
    assert!(
        errors.iter().any(|e| e.contains("saved_change_to_id")),
        "{errors:?}"
    );
}

#[test]
fn strict_targets_report_tableize() {
    let errors = asked(BuildTarget::Rust, "\"BookShelf\".tableize");
    assert!(errors.iter().any(|e| e.contains("tableize")), "{errors:?}");
}

/// A number or a Hash, by what it is given.
#[test]
fn a_scope_that_groups_on_one_path_is_reported() {
    for scope in [
        "flag ? group(:reader) : all",
        "return all unless flag\n    group(:reader)",
    ] {
        let model = format!(
            "class Loan < ApplicationRecord\n  def self.chosen(flag)\n    {scope}\n  end\n\n  def self.asked = Loan.chosen(true).count\nend\n"
        );
        let (_emitted, errors) = app()
            .write("app/models/loan.rb", &model)
            .write(TEST, "")
            .emit(BuildTarget::Ruby);
        assert!(
            errors.iter().any(|e| e.contains("some of its paths")),
            "{scope}: {errors:?}"
        );
    }
}

/// Its key's own question answers something else. The test passes on Rails 8.1.4.
#[test]
fn a_parent_s_question_asks_the_key_s_column() {
    let model = "class Loan < ApplicationRecord\n  belongs_to :shelf, optional: true\n\n  def shelf_id_changed? = false\nend\n";
    let test = r##"require "test_helper"

class LoanTest < ActiveSupport::TestCase
  test "the column" do
    loan = Loan.create!(reader: "ann")
    assert_not loan.shelf_changed?
    loan.shelf_id = Shelf.create!(name: "A").id
    assert loan.shelf_changed?
  end
end
"##;
    app()
        .write("app/models/loan.rb", model)
        .write(TEST, test)
        .run_test(TEST)
        .assert_passes();
}

/// Rails asks the record that stands there, not a reader that may build one.
#[test]
fn a_reader_of_the_model_s_own_is_reported() {
    let model = "class Loan < ApplicationRecord\n  belongs_to :shelf, optional: true\n\n  def shelf\n    super || Shelf.new\n  end\nend\n";
    let test = "require \"test_helper\"\n\nclass LoanTest < ActiveSupport::TestCase\n  test \"asked\" do\n    assert_not Loan.new.shelf_changed?\n  end\nend\n";
    let (_emitted, errors) = app()
        .write("app/models/loan.rb", model)
        .write(TEST, test)
        .emit(BuildTarget::Ruby);
    assert!(
        errors.iter().any(|e| e.contains("shelf_changed?")),
        "{errors:?}"
    );
}
