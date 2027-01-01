//! rqrcode: the gem itself on the ruby family, compiled from its source on Spinel where it is installed.

use roundhouse::build_target::BuildTarget;

use super::rqrcode_gem::{ASSERTIONS, answers, app, expected};

#[test]
fn the_ruby_tree_answers_as_the_gem_does() {
    let run = app().run_ruby(ASSERTIONS);
    run.assert_passes();
    assert_eq!(answers(&run.stdout), expected());
}

#[test]
fn the_spinel_tree_compiles_the_gem_in_place_of_the_package() {
    let (tree, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let read = |path: &str| std::fs::read_to_string(tree.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    let math = read("app/models/rqrcode_core/qrmath.rb");
    assert!(math.contains("EXP_TABLE = ") && math.contains("LOG_TABLE = "), "{math}");
    assert!(!read("spin.toml").contains("rqrcode"));
    assert!(!read("runtime/rqrcode_facade.rb").contains("require"));
}
