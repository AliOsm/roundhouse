//! The native half of `emit_and_run::gem_requires_gem`.

use super::gem_requires_gem_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn the_files_one_gem_requires_of_another_run_natively() {
    let run = contract::app().run_spinel(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("gem requires gem OK"), "{}", run.stdout);
}
