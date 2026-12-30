use super::sti_with_options_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_subclass_keeps_the_validations_under_with_options() {
    app().run_test(TEST).assert_passes();
}

/// One that is not all validations, one whose options are not read, and one that merges two hashes.
#[test]
fn a_block_it_does_not_unroll_is_reported() {
    for block in [
        "with_options optional: true do\n    belongs_to :paper\n    validates :title\n  end",
        "with_options length: { maximum: 5 } do\n    validates :title, length: { minimum: 2 }\n  end",
        "def self.validate(*)\n  end\n\n  with_options on: :create do\n    validate :tidy\n  end",
        "with_options LIMITS do\n    validates :title\n  end",
        "with_options presence: true do\n    validates :title\n    before_save :tidy\n  end",
    ] {
        let note = format!("class NotePaper < Paper\n  LIMITS = {{ presence: true }}.freeze\n\n  {block}\n\n  def tidy\n  end\nend\n");
        let (_emitted, errors) = app().write("app/models/note_paper.rb", &note).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("with_options")), "{block}: {errors:?}");
    }
}
