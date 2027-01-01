//! A Time written to `Rails.cache`: the store in the process kept none, and every read was a miss.

use super::emit_and_run;

const TEST: &str = "test/models/cached_times_test.rb";

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_time_is_read_back_from_the_cache_on_spinel() {
    emit_and_run::real_blog()
        .write(
            TEST,
            r##"require "test_helper"

class CachedTimesTest < ActiveSupport::TestCase
  test "alone and within" do
    at = Time.utc(2026, 1, 2, 3, 4, 5)
    Rails.cache.write("at", at)
    assert_equal "2026-01-02 03:04:05 UTC", Rails.cache.read("at").inspect
    Rails.cache.write("within", { "at" => [at] })
    assert_equal '{"at" => [2026-01-02 03:04:05 UTC]}', Rails.cache.read("within").inspect
    Rails.cache.write("gone", at, expires_in: 0.5)
    assert_equal at, Rails.cache.read("gone")
    sleep 0.6
    assert_nil Rails.cache.read("gone")
  end
end
"##,
        )
        .run_spin_test(TEST)
        .assert_passes();
}
