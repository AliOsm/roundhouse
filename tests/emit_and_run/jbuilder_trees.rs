//! `jbuilder_trees_app` on CRuby.

use super::jbuilder_trees_app::{TEMPLATES, app};

#[test]
fn a_template_is_the_json_jbuilder_builds() {
    let names: Vec<&str> = TEMPLATES.iter().map(|(name, ..)| *name).collect();
    let run = app().run_ruby(&format!(
        r##"
require "stringio"
%w[{}].each do |name|
  status, _, body = Main.run_rack({{ "REQUEST_METHOD" => "GET", "PATH_INFO" => "/#{{name}}", "QUERY_STRING" => "", "HTTP_HOST" => "x", "REMOTE_ADDR" => "1.1.1.1", "rack.input" => StringIO.new("") }})
  text = +""
  body.each {{ |part| text << part }}
  puts "#{{name}} #{{status.to_i}} #{{text}}"
end
"##,
        names.join(" ")
    ));
    run.assert_passes();
    for (name, _, body) in TEMPLATES {
        let line = format!("{name} 200 {body}\n");
        assert!(run.stdout.contains(&line), "{line}\n{}", run.stdout);
    }
}

#[test]
fn an_option_that_changes_what_an_array_of_partials_renders_is_reported() {
    let (_tree, errors) = app()
        .write("app/views/trees/added.json.jbuilder", "json.array! @comments, partial: \"comment\", as: :comment, layout: \"box\"\n")
        .emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("jbuilder")), "{errors:?}");
}
