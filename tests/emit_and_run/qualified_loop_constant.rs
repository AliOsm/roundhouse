//! A `define_method` loop over another class's constant, named by its qualified path, unrolls from that body's
//! literal, as a loop over the class's own constant does. Spinel refused it as runtime-defined methods.

use super::qualified_loop_app::{
    app, concern_hash_app, data_define_array_app, data_define_hash_app, nested_sibling_app,
    rooted_hash_app, CONCERN_HASH_SCRIPT, DATA_DEFINE_ARRAY_SCRIPT, DATA_DEFINE_HASH_SCRIPT,
    LIST, NESTED_SIBLING_SCRIPT, ROOTED_HASH_SCRIPT, SCRIPT,
};
use roundhouse::project::BuildTarget;

#[test]
fn a_loop_over_another_class_s_constant_unrolls() {
    let (_emitted, errors) = app(LIST).emit(BuildTarget::Spinel);
    assert!(!errors.iter().any(|e| e.contains("runtime-defined method")), "{errors:#?}");
    app(LIST).run_ruby(SCRIPT).assert_passes();
}

/// A constant changed in place (in its body or by its qualified path elsewhere), assigned twice (a literal or not),
/// or whose path another module also nests, is not read from a literal.
#[test]
fn a_constant_changed_elsewhere_is_not_unrolled() {
    for list in [
        "class StatusList\n  STATUSES = %i[pending]\n  STATUSES << :failed\nend\n",
        "class StatusList\n  STATUSES = %i[pending failed]\nend\n\nclass StatusList\n  STATUSES = %i[pending]\nend\n",
        "class StatusList\n  STATUSES = %i[pending]\nend\n\nclass StatusFiller\n  StatusList::STATUSES << :failed\nend\n",
        "class StatusList\n  STATUSES = %i[pending]\nend\n\nclass StatusList\n  STATUSES = %i[pending failed].dup\nend\n",
        "class StatusList\n  STATUSES = %i[pending failed]\nend\n\nmodule Nested\n  class StatusList\n    STATUSES = %i[pending]\n  end\nend\n",
    ] {
        let (_emitted, errors) = app(list).emit(BuildTarget::Spinel);
        assert!(errors.iter().any(|e| e.contains("runtime-defined method")), "{list}: {errors:#?}");
    }
}

/// With a loop over the nested path too, that loop unrolls and the top-level one reads neither body, whichever path is matched first.
#[test]
fn a_loop_over_the_nested_path_does_not_unroll_the_top_level_one() {
    let list = "class StatusList\n  STATUSES = %i[pending failed]\nend\n\nmodule Nested\n  class StatusList\n    STATUSES = %i[pending]\n  end\nend\n";
    let nested = "module Nested\n  class Proxy\n    attr_accessor :status\n\n    Nested::StatusList::STATUSES.each do |status|\n      define_method \"#{status}?\" do\n        self.status == status\n      end\n    end\n  end\nend\n";
    let (_emitted, errors) = app(list).write("app/models/nested/proxy.rb", nested).emit(BuildTarget::Spinel);
    assert_eq!(errors.iter().filter(|e| e.contains("runtime-defined method")).count(), 1, "{errors:#?}");
}

#[test]
fn relative_qualified_array_loop_in_data_define_unrolls_and_runs() {
    let (_emitted, errors) = data_define_array_app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    data_define_array_app().run_ruby(DATA_DEFINE_ARRAY_SCRIPT).assert_passes();
}

#[test]
fn relative_qualified_array_loop_in_sibling_class_unrolls_and_runs() {
    let (_emitted, errors) = nested_sibling_app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    nested_sibling_app().run_ruby(NESTED_SIBLING_SCRIPT).assert_passes();
}

#[test]
fn relative_qualified_hash_loop_in_data_define_unrolls_and_runs() {
    let (_emitted, errors) = data_define_hash_app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    data_define_hash_app().run_ruby(DATA_DEFINE_HASH_SCRIPT).assert_passes();
}

#[test]
fn relative_qualified_hash_loop_in_concern_included_into_other_namespace_runs() {
    let (_emitted, errors) = concern_hash_app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    concern_hash_app().run_ruby(CONCERN_HASH_SCRIPT).assert_passes();
}

#[test]
fn rooted_qualified_hash_loop_keeps_leading_root_past_nested_shadow() {
    let (_emitted, errors) = rooted_hash_app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    rooted_hash_app().run_ruby(ROOTED_HASH_SCRIPT).assert_passes();
}
