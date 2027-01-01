//! `through_scopes_app` on CRuby.

use super::through_scopes_app::app;

#[test]
fn a_through_association_reads_by_every_scope_on_its_way() {
    app()
        .run_test("test/models/library_test.rb")
        .assert_passes();
}
