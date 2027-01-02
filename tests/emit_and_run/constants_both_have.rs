//! The Ruby half of `support/constants_both_have.rs`.

use roundhouse::project::BuildTarget;

use super::constants_both_have_app::{SCRIPT, app};

#[test]
fn constants_ruby_and_spinel_have_are_read() {
    app().run_ruby(SCRIPT).assert_passes();
}

/// No strict runtime has them, so each stays an error there.
#[test]
fn a_strict_target_reports_them() {
    let errors = app().emit(BuildTarget::Rust).1;
    for name in [
        "Net::HTTPBadRequest",
        "URI::MailTo",
        "Zlib::BufError",
        "JSON::GeneratorError",
        "Errno::EHOSTDOWN",
        "RUBY_RELEASE_DATE",
    ] {
        assert!(
            errors.iter().any(|e| e.contains(name)),
            "{name}: {errors:#?}"
        );
    }
}
