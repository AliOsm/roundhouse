//! `support/resource_defaults_app.rs` on the Ruby target.

use super::resource_defaults_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_resources_defaults_reach_every_route_it_draws() {
    app().run_test(TEST).assert_passes();
}

/// A value that is no literal is still reported.
#[test]
fn a_default_read_from_elsewhere_is_reported() {
    let (_emitted, errors) = app()
        .edit(
            "config/routes.rb",
            "defaults: { format: \"json\" }",
            "defaults: { format: ENV[\"DESK\"] }",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        errors.iter().any(|e| e.contains("route defaults")),
        "{errors:?}"
    );
}

/// As on `scope`: a value no segment of the path holds is not carried to `params`.
#[test]
fn a_default_no_segment_holds_is_reported() {
    let (_emitted, errors) = app()
        .edit(
            "config/routes.rb",
            "defaults: { format: \"json\" }",
            "defaults: { kind: \"b\" }",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        errors.iter().any(|e| e.contains("carries `kind`")),
        "{errors:?}"
    );
}
