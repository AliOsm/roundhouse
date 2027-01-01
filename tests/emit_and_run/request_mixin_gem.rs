//! See [`super::request_mixin_gem_app`].

use super::request_mixin_gem_app::{ANSWERS, FILES, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_gem_that_gives_requests_methods_answers_them() {
    // CRuby loads the gem itself.
    let lib = super::scratch::dir("request_mixin_gem");
    for (path, source) in FILES {
        let file = lib.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, source).unwrap();
    }
    let asked: Vec<String> = ANSWERS
        .iter()
        .map(|(agent, answer)| format!("[{agent:?}, {answer:?}]"))
        .collect();
    app()
        .run_ruby_env(&format!(
            "[{}].each do |agent, answer|\n  env = {{ \"REQUEST_METHOD\" => \"GET\", \"PATH_INFO\" => \"/desk\", \"QUERY_STRING\" => \"\", \"REMOTE_ADDR\" => \"127.0.0.1\",\n          \"HTTP_HOST\" => \"localhost\", \"HTTP_USER_AGENT\" => agent, \"rack.input\" => StringIO.new(\"\") }}\n  status, _headers, body = Main.run_rack(env)\n  raise [agent, status, body].inspect unless status == 200 && body == [answer]\nend\n",
            asked.join(", ")
        ), &[("RUBYLIB", lib.to_str().unwrap())])
        .assert_passes();
}

fn ruby_under(dir: &std::path::Path) -> String {
    let mut out = String::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out += &ruby_under(&path);
        } else if path.extension().is_some_and(|e| e == "rb") {
            out += &std::fs::read_to_string(&path).unwrap();
        }
    }
    out
}

/// The Spinel tree carries the gem, though the app names none of its constants.
#[test]
fn the_spinel_tree_carries_the_gem_with_its_table_filled() {
    let (tree, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let sources = ruby_under(&tree.join("app"));
    assert!(
        sources.contains(r#""Oak" => { label: "Oak", name: "Oak", kind: "wood" }"#),
        "{sources}"
    );
    let stack =
        std::fs::read_to_string(tree.join("runtime/gem_middleware.rb")).expect("gem_middleware.rb");
    assert!(stack.contains("Rack::DeskKind.new("), "{stack}");
}
