use super::helper_method_params_app::{TEST, app};

#[test]
fn a_view_reads_the_request_where_a_controller_declares_params_a_helper() {
    app().run_test(TEST).assert_passes();
}

/// A reader of the controller's own is what the declaration shows its views.
#[test]
fn a_controllers_own_reader_stays_declared() {
    let own = "class LoansController < ApplicationController\n  attr_reader :request\n  helper_method :request\n\n  def index\n  end\nend\n";
    let page = "<p><%= request.inspect %></p>\n";
    let run = app()
        .write("app/controllers/loans_controller.rb", own)
        .write("app/views/loans/index.html.erb", page);
    let (emitted, errors) = run.emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:?}");
    let view = std::fs::read_to_string(emitted.join("app/views/loans/index.rb")).unwrap();
    assert!(view.contains("controller.request"), "{view}");
}
