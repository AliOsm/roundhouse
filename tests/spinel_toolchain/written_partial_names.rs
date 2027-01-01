//! `written_partial_names_app` on Spinel, which has no Rack dispatcher: the controller renders the page.

use super::written_partial_names_app::app;

const SCRIPT: &str = r##"
def page(action, params)
  controller = DesksController.new
  controller.request_method = "GET"
  controller.params = params
  controller.process_action(action)
  controller.body
end
listed = page(:listed, { "a" => "b" })
raise listed unless listed.include?("<p>slim</p>") && listed.include?("<p>wide1</p>")
counted = page(:counted, { "a" => "b" })
raise counted unless counted.include?("<p>wide1</p>") && counted.include?("<p>slim5</p>")
chosen = page(:chosen, { "big" => "1" })
raise chosen unless chosen.include?("<p>wide3</p>")
rooted = page(:rooted, { "kind" => "wide" })
raise rooted unless rooted.include?("<p>kind wide 4</p>") && rooted.include?("<p>slim</p>")
puts "written names passed"
"##;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_partial_named_by_a_written_out_value_is_rendered_on_spinel() {
    app().run_spinel(SCRIPT).assert_passes();
}
