//! `delegated_alias_app` on Spinel.

use super::delegated_alias_app::app;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn an_alias_of_a_method_a_superclass_delegates_answers_it_on_spinel() {
    app()
        .run_spinel("ann = LoanPolicy.new(Reader.new(\"Ann\"))\nbob = LoanPolicy.new(Reader.new(\"Bob\"))\ngot = [ann.edit?, bob.edit?, ann.blocked?, bob.blocked?].map(&:to_s) + [ann.title, bob.title]\nraise got.inspect unless got == [\"true\", \"false\", \"false\", \"true\", \"Ann\", \"Bob\"]\n")
        .assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_delegated_method_takes_what_the_app_passes_it_on_spinel() {
    app()
        .run_spinel("ann = LoanPolicy.new(Reader.new(\"Ann\"))\ngot = Desk.new.bill(\"Ann\") + [ann.week, ann.month]\nraise got.inspect unless got == [2, 6, 15, 20, 3, 70, 60]\n")
        .assert_passes();
}
