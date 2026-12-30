use super::attr_readonly_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_read_only_column_is_written_once() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn what_it_does_not_keep_is_reported() {
    let reported = |errors: &[String]| errors.iter().any(|e| e.contains("attr_readonly"));
    let (_emitted, errors) = app().emit(BuildTarget::Typescript);
    assert!(reported(&errors), "{errors:?}");
    let (_emitted, errors) = app().write("app/models/reader.rb", "class Reader < ApplicationRecord\n  attr_readonly :age\nend\n").emit(BuildTarget::Ruby);
    assert!(reported(&errors), "{errors:?}");
    let own = "class Reader < ApplicationRecord\n  attr_readonly :name\n\n  def self.readonly_attributes\n    []\n  end\nend\n";
    let (_emitted, errors) = app().write("app/models/reader.rb", own).emit(BuildTarget::Ruby);
    assert!(reported(&errors), "{errors:?}");
    let old = "ActiveRecord.raise_on_assign_to_attr_readonly = false\n";
    let (_emitted, errors) = app().write("config/initializers/readonly.rb", old).emit(BuildTarget::Ruby);
    assert!(reported(&errors), "{errors:?}");
}
