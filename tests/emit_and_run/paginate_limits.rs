use super::paginate_limits_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_relation_keeps_kaminaris_limits() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn an_app_with_no_limit_carries_no_file_for_them() {
    let (emitted, _errors) = app()
        .write("config/initializers/kaminari_config.rb", "")
        .write("app/models/concerns/paged.rb", "module Paged\nend\n")
        .write("app/models/shelf.rb", "class Shelf < ApplicationRecord\nend\n")
        .write("app/controllers/shelves_controller.rb", "class ShelvesController < ApplicationController\n  def index\n    @shelves = Shelf.page(params[:page])\n  end\nend\n")
        .write(TEST, "")
        .emit(BuildTarget::Ruby);
    assert!(!emitted.join("runtime/gems/kaminari/relation.rb").exists());
}

#[test]
fn strict_targets_report_them() {
    let (_emitted, errors) = app().emit(BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("kaminari's page limits")), "{errors:#?}");
}

#[test]
fn a_size_known_only_at_run_time_is_reported() {
    let (_emitted, errors) = app()
        .write("app/models/plant.rb", "class Plant < ApplicationRecord\n  paginates_per ENV.fetch(\"PLANTS\", 5).to_i\nend\n")
        .emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("paginates_per")), "{errors:#?}");
}
