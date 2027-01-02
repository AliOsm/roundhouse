//! End-to-end CRuby runtime, integration, and production-dispatcher tests for
//! `ActionDispatch::Request#accepts` and `Mime::Type.parse`.

use super::request_accepts_app;

const CRUBY_EXTRA_SCRIPT: &str = r##"
# CRuby keeps exact FloatDomainError and arbitrary-precision Bignums in scale_q.
fdom_raised = false
begin
  Mime::Type.parse("text/html;q=1e400, application/json")
rescue FloatDomainError
  fdom_raised = true
end
raise "CRuby must raise FloatDomainError for q=1e400" unless fdom_raised

bignum_got = Mime::Type.parse("text/html;q=1e19, application/json;q=1e20").map(&:to_s)
raise "CRuby Bignum q ordering mismatch: #{bignum_got.inspect}" unless bignum_got == ["application/json", "text/html"]

# Direct production Rack dispatcher checks (no default Accept injected).
def rack_get(path, accept = :omit, content_type = :omit)
  env = {
    "REQUEST_METHOD" => "GET",
    "PATH_INFO" => path,
    "QUERY_STRING" => "",
    "HTTP_HOST" => "localhost",
    "REMOTE_ADDR" => "127.0.0.1",
    "rack.input" => StringIO.new(""),
  }
  env["HTTP_ACCEPT"] = accept unless accept == :omit
  env["CONTENT_TYPE"] = content_type unless content_type == :omit
  status, headers, body = Main.run_rack(env)
  [status, headers, body.join]
end

status, _headers, body = rack_get("/docs", :omit, :omit)
raise "absent Accept + absent CT on /docs: got #{[status, body].inspect}" unless status == 404

status, _headers, body = rack_get("/accepts/show", :omit, :omit)
raise "absent Accept + absent CT on /accepts/show: got #{[status, body].inspect}" unless status == 200 && body == "nil"

status, _headers, body = rack_get("/docs", :omit, "text/html")
raise "absent Accept + text/html CT on /docs: got #{[status, body].inspect}" unless status == 200 && body == "docs:text/html"

status, _headers, body = rack_get("/docs", :omit, "application/json; charset=utf-8")
raise "absent Accept + json CT on /docs: got #{[status, body].inspect}" unless status == 404

status, headers, body = rack_get("/docs", "text/html, foo", :omit)
ct = (headers["content-type"] || headers["Content-Type"]).to_s
raise "invalid Accept on guarded /docs: got #{[status, ct, body].inspect}" unless status == 406 && body == "" && ct == "text/html; charset=utf-8"

status, headers, body = rack_get("/accepts/show", "text/html, foo", :omit)
ct = (headers["content-type"] || headers["Content-Type"]).to_s
raise "invalid Accept on /accepts/show: got #{[status, ct, body].inspect}" unless status == 406 && body == "" && ct == "text/html; charset=utf-8"

status, _headers, body = rack_get("/docs", "application/json;q=0.2, text/html;q=0.9", :omit)
raise "q-reordered Accept on /docs: got #{[status, body].inspect}" unless status == 200 && body == "docs:text/html,application/json"

puts "cruby request_accepts dispatcher passed"
"##;

#[test]
fn request_accepts_and_mime_parse_cruby() {
    request_accepts_app::app()
        .run_test(request_accepts_app::TEST)
        .assert_passes();

    let script = format!("{}\n{}", request_accepts_app::EDGE_CASE_SCRIPT, CRUBY_EXTRA_SCRIPT);
    let run = request_accepts_app::app().run_ruby(&script);
    run.assert_passes();
    assert!(
        run.stdout.contains("request_accepts edge cases passed"),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout.contains("cruby request_accepts dispatcher passed"),
        "{}",
        run.stdout
    );
}
