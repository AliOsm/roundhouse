//! How many broadcasts a test asks for, and what CRuby alone does with a run of refreshes.

use super::turbo_counts_contract as contract;

#[test]
fn a_test_counts_broadcasts() {
    contract::overlay().run_test(contract::TEST).assert_passes();
}

/// Not on Spinel, which sends each: it has no timer a request may leave behind.
#[test]
fn a_run_of_refreshes_is_sent_once() {
    let test = "test/models/refreshes_test.rb";
    contract::overlay()
        .write(
            test,
            r##"require "test_helper"

class RefreshesTest < ActiveSupport::TestCase
  include ActionCable::TestHelper, ActiveJob::TestHelper

  test "one for a request, and in a test at once" do
    channel = Turbo::StreamsChannel
    Turbo::ThreadDebouncer.with(debouncer_class: Turbo::Debouncer) do
      perform_enqueued_jobs do
        3.times { channel.broadcast_refresh_later_to "page", request_id: "a" }
        channel.broadcast_refresh_later_to "page", request_id: "b"
        assert_equal 0, broadcasts("page").length
        %w[a b].each { |id| channel.refresh_debouncer_for("page", request_id: id).wait }
      end
    end
    sent = broadcasts("page").map { |text| JSON.parse(text) }
    assert_equal %w[a b].map { |id| %(<turbo-stream request-id="#{id}" action="refresh"></turbo-stream>) }, sent.sort
    perform_enqueued_jobs { 2.times { channel.broadcast_refresh_later_to "now" } }
    assert_equal 2, broadcasts("now").length
  end

  test "a route named as the test runs" do
    name = "edit_article"
    assert_equal edit_article_path(articles(:one)), send("#{name}_path", articles(:one))
  end
end
"##,
        )
        .run_test(test)
        .assert_passes();
}
