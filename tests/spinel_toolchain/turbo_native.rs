//! `Turbo::Native::Navigation`, compiled natively. The CRuby twin is `emit_and_run/turbo_native.rs`.

use super::turbo_native_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_native_app_is_sent_to_its_page_and_a_browser_is_redirected_natively() {
    contract::overlay().run_spin_test(contract::TEST).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_refresh_carries_the_id_of_the_request_that_caused_it_natively() {
    contract::refreshes().run_spin_test(contract::REFRESH_TEST).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn the_predicate_is_a_method_of_the_controller_natively() {
    contract::predicates().run_spin_test(contract::PREDICATES_TEST).assert_passes();
}
