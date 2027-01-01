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

/// The Spinel tree carries the gem, though the app names none of its constants.
#[test]
fn the_spinel_tree_carries_the_gem_with_its_table_filled() {
    let (tree, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let table = std::fs::read_to_string(tree.join("app/models/rack/desk_kind/table.rb"))
        .expect("the gem's table");
    assert!(
        table.contains(r#""Oak" => { label: "Oak", name: "Oak", kind: "wood" }"#),
        "{table}"
    );
    let stack =
        std::fs::read_to_string(tree.join("runtime/gem_middleware.rb")).expect("gem_middleware.rb");
    assert!(stack.contains("Rack::DeskKind.new("), "{stack}");
}
