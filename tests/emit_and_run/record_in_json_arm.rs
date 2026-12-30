use super::record_in_json_arm_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_json_arm_renders_a_record_no_writer_covers() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn it_is_not_reported_on_spinel() {
    let (_emitted, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:?}");
}

/// The encoder is handed the record alone.
#[test]
fn an_included_association_is_still_reported() {
    let controller = "class LoansController < ApplicationController\n  def show\n    @card = Card.find(params[:id])\n    respond_to do |format|\n      format.html { render plain: \"html\" }\n      format.json { render json: @card, include: :loan }\n    end\n  end\nend\n";
    let (_emitted, errors) = app().write("app/controllers/loans_controller.rb", controller).emit(BuildTarget::Spinel);
    assert!(errors.iter().any(|e| e.contains("format.json")), "{errors:?}");
}
