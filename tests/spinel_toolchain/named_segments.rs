//! A route's segments given by name, compiled natively: a test's `shelf_url(id: 7)` was `/shelves/0`.

use super::named_segments_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_segment_is_taken_by_name_natively() {
    contract::overlay().run_spin_test(contract::TEST).assert_passes();
}
