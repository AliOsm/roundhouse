//! Spinel AOT toolchain twin for `ActionDispatch::Request#accepts` and
//! `Mime::Type.parse` (route/controller tests, direct edge-case table, and
//! production HTTP dispatcher).

use super::request_accepts_app;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn request_accepts_route_and_controller_spinel() {
    request_accepts_app::app()
        .run_spin_test(request_accepts_app::TEST)
        .assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn request_accepts_mime_parse_edge_cases_spinel() {
    let run = request_accepts_app::app().run_spinel(request_accepts_app::EDGE_CASE_SCRIPT);
    run.assert_passes();
    assert!(
        run.stdout.contains("request_accepts edge cases passed"),
        "{}",
        run.stdout
    );
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn request_accepts_production_dispatcher_spinel() {
    let tree = request_accepts_app::app().native_http_tree();
    let server = super::native_http::Server::start(&tree);

    let ok_html = server.get_with_headers("/docs", &[("Accept", "text/html")]);
    assert_eq!(
        (ok_html.status, ok_html.body.as_str()),
        (200, "docs:text/html"),
        "{}",
        server.log()
    );

    let rejected_json = server.get_with_headers("/docs", &[("Accept", "application/json")]);
    assert_eq!(rejected_json.status, 404, "{}", server.log());

    let absent_both = server.get("/docs");
    assert_eq!(absent_both.status, 404, "{}", server.log());

    let fallback_ct = server.get_with_headers("/docs", &[("Content-Type", "text/html")]);
    assert_eq!(
        (fallback_ct.status, fallback_ct.body.as_str()),
        (200, "docs:text/html"),
        "{}",
        server.log()
    );

    for path in ["/docs", "/accepts/show"] {
        let invalid = server.get_with_headers(path, &[("Accept", "text/html, foo")]);
        assert_eq!(
            (invalid.status, invalid.body.as_str()),
            (406, ""),
            "{path}: {}",
            server.log()
        );
        assert_eq!(
            invalid.headers.get("content-type").map(String::as_str),
            Some("text/html; charset=utf-8"),
            "{path}: headers={:?}\n{}",
            invalid.headers,
            server.log()
        );
    }
}
