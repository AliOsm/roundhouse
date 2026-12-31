use super::paginate_array_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_page_of_an_array_answers_as_kaminari() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn strict_targets_report_it() {
    let (_emitted, errors) = app().emit(BuildTarget::Rust);
    assert!(
        errors.iter().any(|e| e.contains("Kaminari.paginate_array")),
        "{errors:#?}"
    );
}

#[test]
fn padding_is_reported() {
    let model = "class Shelf < ApplicationRecord\n  def self.labels(page, per)\n    Kaminari.paginate_array([1, 2]).page(page).per(per).padding(1)\n  end\nend\n";
    let (_emitted, errors) = app()
        .write("app/models/shelf.rb", model)
        .write(TEST, "")
        .emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("padding")), "{errors:?}");
}
