//! `class_comparison_app` on CRuby.

use super::class_comparison_app::app;

#[test]
fn a_compared_class_says_what_a_value_is() {
    app()
        .run_test("test/controllers/loans_controller_test.rb")
        .assert_passes();
}

#[test]
fn a_class_is_compared_by_its_ancestors_in_typescript() {
    let (tree, errors) = super::emit_and_run::empty_app()
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("app/services/low_shelf.rb", "class LowShelf < Shelf\nend\n")
        .write(
            "app/services/shelf.rb",
            "class Shelf\n  def self.below?(value) = value.class == Class && Shelf > value\n  def self.at_most?(value) = value.class == Class && value <= Shelf\nend\n",
        )
        .write(
            "app/services/shelf_user.rb",
            "class ShelfUser\n  def read = [Shelf.below?(LowShelf), Shelf.at_most?(\"x\")]\nend\n",
        )
        .emit(roundhouse::project::BuildTarget::Typescript);
    assert!(errors.is_empty(), "{errors:#?}");
    let shelf = std::fs::read_to_string(tree.join("app/models/shelf.ts")).expect("shelf.ts");
    assert!(shelf.contains("value.prototype instanceof Shelf"), "{shelf}");
    // Each operand is written once: a call there runs once.
    assert!(shelf.contains("((__l, __r) => __l === __r || __l.prototype instanceof __r)(value, Shelf)"), "{shelf}");
}
