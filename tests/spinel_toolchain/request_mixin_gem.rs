//! See [`super::request_mixin_gem_app`].

use super::native_http;
use super::request_mixin_gem_app::{ANSWERS, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_gem_that_gives_requests_methods_answers_them_on_spinel() {
    let tree = app().native_http_tree();
    let server = native_http::Server::start(&tree);
    for (agent, answer) in ANSWERS {
        let response = server.get_with_headers("/desk", &[("User-Agent", agent)]);
        assert_eq!(
            (response.status, response.body.as_str()),
            (200, answer),
            "{}",
            server.log()
        );
    }
}
