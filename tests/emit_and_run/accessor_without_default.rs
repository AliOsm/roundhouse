//! `mattr_accessor :api_key` with no `default:` starts nil, and leaves a value a parent or an earlier line set.

use super::accessor_without_default_app::{app, CHECK};

#[test]
fn an_accessor_without_a_default_starts_nil_and_keeps_what_is_set() {
    app().run_ruby(CHECK).assert_passes();
}
