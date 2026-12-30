//! How many broadcasts a test asks for, as `Turbo::Broadcastable::TestHelper` reads it.

use super::emit_and_run;

pub const TEST: &str = "test/models/counts_test.rb";

pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write(
        TEST,
        r##"require "test_helper"

class CountsTest < ActiveSupport::TestCase
  include Turbo::Broadcastable::TestHelper

  test "any number, a number and none" do
    article = articles(:one)
    2.times { article.broadcast_replace_to "counted" }
    assert_turbo_stream_broadcasts "counted"
    assert_turbo_stream_broadcasts "counted", count: 2
    assert_no_turbo_stream_broadcasts "elsewhere"
    assert_raises(Minitest::Assertion) { assert_turbo_stream_broadcasts "elsewhere" }
    assert_raises(Minitest::Assertion) { assert_turbo_stream_broadcasts "counted", count: 1 }
    assert_raises(Minitest::Assertion) { assert_no_turbo_stream_broadcasts "counted" }
  end
end
"##,
    )
}
