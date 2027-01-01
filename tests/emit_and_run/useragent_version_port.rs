//! CRuby emit-and-run half for `UserAgent#bot?` and `UserAgent::Version`.

use super::useragent_version_port_app::{TEST, app};

#[test]
fn useragent_bot_and_version_port_run_on_cruby() {
    app().run_test(TEST).assert_passes();
}

/// CRuby-only Bignum `ArgumentError` probe (`2**70` overflows Spinel's
/// fixed-width integers, so it stays out of the Spinel-compiled app).
#[test]
fn useragent_version_bignum_comparison_error_matches_cruby() {
    app()
        .run_ruby(
            r#"
            v = UserAgent::Version.new("1.2")
            msg = begin
              v < (2**70)
              "no raise"
            rescue ArgumentError => e
              e.message
            end
            raise "unexpected message: #{msg.inspect}" unless msg == "comparison of UserAgent::Version with Integer failed"
            "#,
        )
        .assert_passes();
}
