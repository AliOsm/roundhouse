use super::emit_and_run::Overlay;
use super::paginate_helper_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn the_pagination_links_are_kaminari_s() {
    app().run_test(TEST).assert_passes();
}

fn refused(app: Overlay) {
    let (_emitted, errors) = app.write(TEST, "").emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("paginate")), "{errors:#?}");
}

#[test]
fn a_call_whose_links_or_templates_are_not_known_here_is_reported() {
    for call in [
        "paginate @shelves, theme: params[:theme]",
        "paginate @shelves, theme: \"missing\"",
        "paginate @shelves, views_prefix: \"admin\"",
        "paginate @shelves, params: { action: \"short\" }",
        "paginate @shelves, **options",
        "paginate Shelf.order(:id).page(params[:page])",
    ] {
        refused(app().write("app/views/shelves/index.html.erb", &format!("<%= {call} %>\n")));
    }
}

#[test]
fn a_route_with_the_page_in_its_path_is_reported() {
    let routes = "Rails.application.routes.draw do\n  get \"/shelves\", to: \"shelves#index\"\n  get \"/shelves/page/:page\", to: \"shelves#index\"\n  get \"/shelves/short\", to: \"shelves#short\"\n  get \"/shelves/list\", to: \"shelves#list\"\nend\n";
    refused(app().write("config/routes.rb", routes));
}

#[test]
fn strict_targets_report_it() {
    let (_emitted, errors) = app().emit(BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("app/views/shelves/index.html.erb")), "{errors:#?}");
}
