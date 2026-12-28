//! `route_forms_app` in the Spinel binary.

use super::route_forms_app;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn each_form_draws_what_rails_draws() {
    let run = route_forms_app::drawn_app().run_spinel(route_forms_app::DRAWN_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains(route_forms_app::DRAWN), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_constraint_the_path_has_no_segment_for_is_asked_of_the_request() {
    let run = route_forms_app::asked_app().run_spinel(route_forms_app::ASKED_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains(route_forms_app::ASKED), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_requirement_written_twice_is_the_one_rails_takes() {
    let run = route_forms_app::ordered_app().run_spinel(route_forms_app::ORDERED_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains(route_forms_app::ORDERED), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn the_forms_beside_them_are_as_rails() {
    let run = route_forms_app::beside_app().run_spinel(route_forms_app::BESIDE_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains(route_forms_app::BESIDE), "{}", run.stdout);
}
