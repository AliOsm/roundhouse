//! `support/inherited_concern_macro_app.rs` on the Ruby target.

use super::inherited_concern_macro_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_macro_of_the_base_models_concern_declares_on_the_model_that_calls_it() {
    app().run_test(TEST).assert_passes();
}

/// Which class the call runs on is known only then: a target that binds it where it is written reports it.
#[test]
fn a_call_only_subclasses_answer_is_reported_where_it_is_bound_early() {
    for target in [
        BuildTarget::Rust,
        BuildTarget::Go,
        BuildTarget::Typescript,
        BuildTarget::Elixir,
    ] {
        let (_emitted, errors) = super::emit_and_run::real_blog()
            .write(
                "app/models/application_record.rb",
                "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\n\n  def self.described\n    \"a \" + noun\n  end\nend\n",
            )
            .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  def self.noun\n    \"article\"\n  end\n\n")
            .emit(target);
        assert!(
            errors.iter().any(|e| e.contains("only subclasses define")),
            "{}: {errors:?}",
            target.as_str()
        );
    }
}

/// A subclass that answers through `method_missing` may answer anything, so the others' type is not the call's.
#[test]
fn a_subclass_with_method_missing_keeps_the_call_open() {
    let sorter =
        "class Sorter\n  def self.tagged?\n    value = tag\n    value.present?\n  end\nend\n";
    let run = super::emit_and_run::real_blog()
        .write("app/models/sorter.rb", sorter)
        .write("app/models/sorter_a.rb", "class SorterA < Sorter\n  def self.tag\n    1\n  end\nend\n")
        .write(
            "app/models/sorter_b.rb",
            "class SorterB < Sorter\n  def self.method_missing(name, *args)\n    nil\n  end\n\n  def self.respond_to_missing?(name, all = false)\n    true\n  end\nend\n",
        )
        .write(
            "test/models/sorter_test.rb",
            "require \"test_helper\"\n\nclass SorterTest < ActiveSupport::TestCase\n  test \"each answers for itself\" do\n    assert_equal [true, false], [SorterA.tagged?, SorterB.tagged?]\n  end\nend\n",
        )
        .run_test("test/models/sorter_test.rb");
    run.assert_passes();
}
