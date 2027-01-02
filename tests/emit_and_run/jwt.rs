//! jwt: the gem itself on the ruby family.

use super::jwt_gem::{ASSERTIONS, V2, V3, answers, app, expected};

#[test]
fn the_ruby_tree_runs_the_version_the_app_locks() {
    for version in [V2, V3] {
        let run = app(version).run_ruby(ASSERTIONS);
        run.assert_passes();
        assert_eq!(answers(&run.stdout), expected(version), "jwt {version}");
    }
}
