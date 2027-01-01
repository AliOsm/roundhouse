//! `written_partial_names_app` on CRuby, and the names that stay reported.

use super::written_partial_names_app::app;

#[test]
fn a_partial_named_by_a_written_out_value_is_rendered() {
    app()
        .run_test("test/controllers/desks_controller_test.rb")
        .assert_passes();
}

#[test]
fn a_name_with_a_value_that_is_not_written_out_is_reported() {
    for template in [
        "<% kinds = %w[slim wide] %><% kinds << params[:kind] %><% kinds.each do |kind| %><%= render partial: kind %><% end %>",
        "<% kinds = %w[slim wide] %><% kinds.each do |kind| %><% kind = params[:kind] if params[:kind] %><%= render partial: kind %><% end %>",
        "<% [\"slim\", params[:kind]].each do |kind| %><%= render partial: kind %><% end %>",
        "<% kinds = %w[slim] %><% [%w[wide]].each do |kinds| %><% kinds.each do |kind| %><%= render partial: kind %><% end %><% end %>",
        "<% kind = +\"slim\" %><% kind << params[:kind] %><%= render partial: kind %>",
        "<% kind = +\"slim\" %><% kind.setbyte(0, 119) %><%= render partial: kind %>",
        "<%= render partial: \"/#{params[:kind]}\" %>",
    ] {
        let (_, errors) = app()
            .write("app/views/desks/listed.html.erb", template)
            .emit(roundhouse::project::BuildTarget::Ruby);
        assert!(
            errors.iter().any(|e| e.contains("render")),
            "{template}: {errors:?}"
        );
    }
}
