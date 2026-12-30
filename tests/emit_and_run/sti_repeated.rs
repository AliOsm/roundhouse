use super::sti_repeated_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn an_association_written_again_adds_its_check_alone() {
    app().run_test(TEST).assert_passes();
}

/// Another class, another key, an option the model does not have, a value only the program knows, and a `belongs_to` of
/// the class itself make another association.
#[test]
fn one_written_otherwise_is_reported() {
    for call in [
        "belongs_to :shelf, class_name: \"Desk\"",
        "belongs_to :shelf, foreign_key: :desk_id",
        "belongs_to :shelf, optional: false, dependent: :destroy",
        "belongs_to :desk, optional: true, autosave: true",
        "has_many :marks, as: :markable, dependent: :delete_all",
        "has_many :marks, as: :markable, dependent: :destroy, inverse_of: :markable",
        "KEY = :desk_id\n  belongs_to :shelf, foreign_key: KEY",
        "SCOPE = -> { where(id: 1) }\n  belongs_to :shelf, SCOPE",
        "def self.belongs_to(name, **) = super(name, optional: true)\n  belongs_to :shelf",
    ] {
        let note = format!("class NotePaper < Paper\n  {call}\nend\n");
        let (_emitted, errors) = app().write("app/models/note_paper.rb", &note).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("NotePaper")), "{call}: {errors:?}");
    }
}
