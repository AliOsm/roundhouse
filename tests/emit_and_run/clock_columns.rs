//! `support/clock_columns_app.rs` on the Ruby target.

use super::clock_columns_app::{TEST, app, script};
use roundhouse::project::BuildTarget;

#[test]
fn a_time_column_is_a_time_of_day_as_in_rails() {
    for zoned in [false, true] {
        let run = app(zoned).run_ruby(&script(zoned));
        run.assert_passes();
        assert!(run.stdout.contains("time columns passed"), "{}", run.stdout);
    }
}

#[test]
fn a_time_column_is_loaded_submitted_and_rendered_as_in_rails() {
    for zoned in [false, true] {
        app(zoned).run_test(TEST).assert_passes();
    }
}

#[test]
fn an_app_without_a_time_column_ships_none_of_it() {
    for target in [BuildTarget::Ruby, BuildTarget::Jruby, BuildTarget::Spinel] {
        let (tree, _) = super::emit_and_run::real_blog().emit(target);
        assert!(!tree.join("runtime/active_record_clock_columns.rb").exists() && !tree.join("runtime/active_support_clock_parts.rb").exists());
        let boot = std::fs::read_to_string(tree.join("boot.rb")).expect("boot.rb");
        assert!(!boot.contains("clock"), "{boot}");
    }
}
