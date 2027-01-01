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

#[test]
fn a_require_of_a_file_outside_every_gem_is_not_a_gems() {
    let host = concat!(env!("CARGO_MANIFEST_DIR"), "/runtime/ruby/rails");
    let (tree, _errors) = contract::app().write("config/initializers/host.rb", &format!("require \"{host}\"\n")).emit(BuildTarget::Spinel);
    assert!(tree.join("app/models/paper/base/format.rb").exists());
}
