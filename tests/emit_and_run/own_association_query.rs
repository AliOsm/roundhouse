use super::own_association_query_app::{TEST, app};

#[test]
fn a_query_on_its_own_association_is_handed_on() {
    app().run_test(TEST).assert_passes();
}

/// A relation's `find_by` is its own, whatever the model's class makes of the name. The test passes on Rails 8.1.4.
#[test]
fn a_query_finds_by_itself_where_the_class_overrides_it() {
    let test = r##"require "test_helper"

class LoanTest < ActiveSupport::TestCase
  test "the relation's own" do
    library = Library.create!(name: "north")
    ann = library.loans.create!(reader: "ann")
    assert_equal "asked the class", Loan.find_by(reader: "ann")
    assert_equal ann.id, library.of("ann").find_by(returned: false).id
    assert_nil library.of("ben").find_by(returned: false)
  end
end
"##;
    app()
        .write("app/models/concerns/loud.rb", "module Loud\n  def find_by(*)\n    \"asked the class\"\n  end\nend\n")
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\n  extend Loud\n  belongs_to :library\n  scope :out, -> { where(returned: false) }\nend\n")
        .write("test/models/loan_test.rb", test)
        .run_test("test/models/loan_test.rb")
        .assert_passes();
}

/// So a module the program does not define leaves the record known.
#[test]
fn a_query_finds_a_known_record_of_an_extended_class() {
    let library = "class Library < ApplicationRecord\n  has_many :loans\n  def of(reader)\n    loans.where(reader: reader).find_by(returned: false).asked_nothing\n  end\nend\n";
    let (_emitted, errors) = app()
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\n  extend Outer::Finders\n  belongs_to :library\nend\n")
        .write("app/models/library.rb", library)
        .emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("asked_nothing") && e.contains("Loan")), "{errors:#?}");
}
