//! CRuby emit-and-run half for `ActiveSupport::Duration.parse` and
//! `ActiveSupport::Duration::ISO8601Parser::ParsingError`.

use super::duration_parse_app::{TEST, app};

#[test]
fn duration_parse_and_parsing_error_run_on_cruby() {
    app().run_test_frozen(TEST).assert_passes();
}
