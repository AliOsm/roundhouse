use super::current_page_in_helper_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_helper_asks_for_the_current_page() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn it_is_not_reported_on_spinel() {
    let (_emitted, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:?}");
}

/// No request to read there; and a record or another method is Rails' `url_for` to answer.
#[test]
fn what_nothing_answers_is_still_reported() {
    let (_emitted, errors) = app().emit(BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("current_page?")), "{errors:?}");
    for call in ["current_page?(Loan.first!)", "current_page?(\"/loans\", method: :post)", "current_page?(action: \"new\")"] {
        let helper = format!("module LoansHelper\n  def here?(path)\n    {call}\n  end\nend\n");
        let (_emitted, errors) = app()
            .write("app/helpers/loans_helper.rb", &helper)
            .write("app/views/loans/new.html.erb", "<%= here?(1) %>")
            .emit(BuildTarget::Spinel);
        assert!(errors.iter().any(|e| e.contains("current_page?")), "{call}: {errors:?}");
    }
}
