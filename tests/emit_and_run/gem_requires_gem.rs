//! The Spinel emit of `support/gem_requires_gem.rs`; the ruby family keeps loading the installed gems.

use roundhouse::build_target::BuildTarget;

use super::gem_requires_gem_contract as contract;

#[test]
fn the_spinel_emit_carries_the_files_one_gem_requires_of_another() {
    let (tree, errors) = contract::app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let base = |file: &str| tree.join(format!("app/models/paper/base/{file}.rb")).exists();
    // `trim` through `format`, and not the file nothing requires.
    assert_eq!((base("format"), base("trim"), base("unused")), (true, true, false));
}
