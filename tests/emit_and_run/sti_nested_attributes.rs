use super::sti_nested_attributes_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_subclass_accepts_attributes_for_its_records() {
    app().run_test(TEST).assert_passes();
}

/// A method the model may not have, a callback that would run too late there, an association of the model's own, and a
/// writer of the model's own.
#[test]
fn one_the_model_cannot_stand_for_is_reported() {
    let many =
        "has_many :folds, class_name: \"Fold\", foreign_key: \"paper_id\", inverse_of: :paper";
    let own = "  def folds_attributes=(given)\n    self.name = given.to_s\n  end\n";
    for (body, model) in [
        (
            format!(
                "{many}\n  accepts_nested_attributes_for :folds, reject_if: :flat?\n\n  def flat?(given)\n    given[:side].blank?\n  end"
            ),
            "",
        ),
        (
            format!(
                "after_save :count_folds\n  {many}\n  accepts_nested_attributes_for :folds\n\n  def count_folds\n    folds.size\n  end"
            ),
            "",
        ),
        ("accepts_nested_attributes_for :marks".to_string(), ""),
        (
            format!("{many}\n  accepts_nested_attributes_for :folds"),
            own,
        ),
    ] {
        let (_emitted, errors) = app()
            .write(
                "app/models/paper.rb",
                &format!("class Paper < ApplicationRecord\n  has_many :marks\n{model}end\n"),
            )
            .write("app/models/note_paper.rb", "class NotePaper < Paper\nend\n")
            .write(
                "app/models/map_paper.rb",
                &format!("class MapPaper < Paper\n  {body}\nend\n"),
            )
            .emit(BuildTarget::Ruby);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("accepts_nested_attributes_for") && e.contains("MapPaper")),
            "{body}: {errors:?}"
        );
    }
}
