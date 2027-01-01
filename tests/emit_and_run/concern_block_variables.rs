use super::concern_block_variables_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn an_included_block_reads_what_the_concern_writes() {
    app().run_test(TEST).assert_passes();
}

/// One nothing writes is still told.
#[test]
fn a_variable_nothing_writes_is_reported() {
    let concern = "module Stamped\n  extend ActiveSupport::Concern\n\n  attr_writer :unstamped\n\n  included do\n    def stamped? = @unstampd.size > 1\n  end\nend\n";
    let (_emitted, errors) = app()
        .write("app/models/concerns/stamped.rb", concern)
        .emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("`size` on nil")), "{errors:?}");
}
