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
            format!(
                "{many}\n  accepts_nested_attributes_for :folds\n  after_create :tag_folds\n\n  def tag_folds\n    Fold.where(paper_id: id).update_all(side: \"tagged\")\n  end"
            ),
            "",
        ),
        (
            format!("{many}\n  accepts_nested_attributes_for :folds"),
            own,
        ),
        (
            format!("{many}\n  accepts_nested_attributes_for :folds"),
            "  around_save :told\n\n  def told\n    yield\n  end\n",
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

/// A class between the two answers the writer first, and one under it may run a callback in between.
#[test]
fn one_beside_other_subclasses_is_reported() {
    let many = "has_many :folds, class_name: \"Fold\", foreign_key: \"paper_id\", inverse_of: :paper\n  accepts_nested_attributes_for :folds";
    for (above, below) in [
        (
            "  def folds_attributes=(given)\n    self.name = given.to_s\n  end\n",
            "",
        ),
        (
            "",
            "  after_create :tag_folds\n\n  def tag_folds\n    Fold.where(paper_id: id).update_all(side: \"tagged\")\n  end\n",
        ),
    ] {
        let (_emitted, errors) = app()
            .write("app/models/note_paper.rb", "class NotePaper < Paper\nend\n")
            .write(
                "app/models/large_paper.rb",
                &format!("class LargePaper < Paper\n{above}end\n"),
            )
            .write(
                "app/models/map_paper.rb",
                &format!("class MapPaper < LargePaper\n  {many}\nend\n"),
            )
            .write(
                "app/models/sea_map_paper.rb",
                &format!("class SeaMapPaper < MapPaper\n{below}end\n"),
            )
            .emit(BuildTarget::Ruby);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("accepts_nested_attributes_for") && e.contains("MapPaper")),
            "{above}{below}: {errors:?}"
        );
    }
}

/// Which opening Rails loads first is not known here.
#[test]
fn a_callback_in_another_opening_is_reported() {
    let (_emitted, errors) = app()
        .write(
            "app/models/map_paper_tags.rb",
            "class MapPaper < Paper\n  after_create :tag_folds\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("accepts_nested_attributes_for") && e.contains("MapPaper")),
        "{errors:?}"
    );
}
