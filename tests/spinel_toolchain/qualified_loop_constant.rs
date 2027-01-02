//! The Spinel lane of `emit_and_run::qualified_loop_constant`.

use super::qualified_loop_app::{
    app, concern_hash_app, data_define_array_app, data_define_hash_app, nested_sibling_app,
    rooted_hash_app, CONCERN_HASH_SCRIPT, DATA_DEFINE_ARRAY_SCRIPT, DATA_DEFINE_HASH_SCRIPT,
    LIST, NESTED_SIBLING_SCRIPT, ROOTED_HASH_SCRIPT, SCRIPT,
};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_loop_over_another_class_s_constant_unrolls_on_spinel() {
    app(LIST).run_spinel(SCRIPT).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn relative_qualified_array_loop_in_data_define_unrolls_on_spinel() {
    data_define_array_app().run_spinel(DATA_DEFINE_ARRAY_SCRIPT).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn relative_qualified_array_loop_in_sibling_class_unrolls_on_spinel() {
    nested_sibling_app().run_spinel(NESTED_SIBLING_SCRIPT).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn relative_qualified_hash_loop_in_data_define_unrolls_on_spinel() {
    data_define_hash_app().run_spinel(DATA_DEFINE_HASH_SCRIPT).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn relative_qualified_hash_loop_in_concern_included_into_other_namespace_runs_on_spinel() {
    concern_hash_app().run_spinel(CONCERN_HASH_SCRIPT).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn rooted_qualified_hash_loop_keeps_leading_root_past_nested_shadow_on_spinel() {
    rooted_hash_app().run_spinel(ROOTED_HASH_SCRIPT).assert_passes();
}
