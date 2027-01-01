//! A route's segments given by name, on CRuby.

use super::named_segments_contract as contract;

#[test]
fn a_segment_is_taken_by_name() {
    contract::overlay().run_test(contract::TEST).assert_passes();
}
