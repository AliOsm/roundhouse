//! `route_params_app` answered by the server `spin build` makes.

use super::native_http;
use super::route_params_app::{ANSWERS, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn params_hold_the_controller_and_the_action() {
    let tree = app().native_http_tree();
    let server = native_http::Server::start(&tree);
    for (path, body) in ANSWERS {
        let response = server.get(path);
        assert_eq!((response.status, response.body.as_str()), (200, *body), "{path}\n{}", server.log());
    }
}
