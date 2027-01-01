//! The native half of `emit_and_run::accessor_without_default`: the guard that sets nil only where nothing has set the
//! variable, `defined?(@@x)`, answers in load order as CRuby's does.

use super::accessor_without_default_app::{app, CHECK};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_accessor_without_a_default_starts_nil_and_keeps_what_is_set_natively() {
    app().run_spinel_with_db(CHECK).assert_passes();
}
