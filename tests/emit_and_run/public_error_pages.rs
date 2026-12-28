//! `public_error_pages_app` on CRuby.

use super::public_error_pages_app::{ANSWERS, app};

#[test]
fn an_error_is_answered_with_the_apps_own_page() {
    let asked: String = ANSWERS.iter().map(|(path, accept, ..)| format!("[{path:?}, {accept:?}], ")).collect();
    let run = app().run_ruby(&format!(
        r##"
require "stringio"
[{asked}].each do |path, accept|
  env = {{ "REQUEST_METHOD" => "GET", "PATH_INFO" => path, "QUERY_STRING" => "", "HTTP_HOST" => "x", "REMOTE_ADDR" => "1.1.1.1", "rack.input" => StringIO.new("") }}
  env["HTTP_ACCEPT"] = accept unless accept.empty?
  status, headers, body = Main.run_rack(env)
  text = +""
  body.each {{ |part| text << part }}
  puts [path, accept, status.to_i, headers.to_h.transform_keys(&:downcase)["content-type"], text].inspect
end
"##
    ));
    run.assert_passes();
    for (path, accept, status, kind, body) in ANSWERS {
        let line = format!("[{path:?}, {accept:?}, {status}, {kind:?}, {body:?}]");
        assert!(run.stdout.contains(&line), "{line}\n{}", run.stdout);
    }
}
