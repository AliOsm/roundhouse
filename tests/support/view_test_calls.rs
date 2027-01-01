//! turbo-rails' helpers called bare in an `ActionView::TestCase`, with what the test holds. The answers are turbo-rails 2.0.23's.

use super::emit_and_run;

pub const TEST: &str = "test/helpers/frames_helper_test.rb";

pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write(
        TEST,
        r##"require "test_helper"

class GivenChannel; end

class FramesHelperTest < ActionView::TestCase
  setup { @held = articles(:one) }

  test "a frame" do
    record = articles(:two)
    assert_dom_equal %(<turbo-frame id="tray"><p>tray!</p></turbo-frame>), turbo_frame_tag("tray") { tag.p("tray!") }
    assert_dom_equal %(<turbo-frame id="part_article_#{record.id}"></turbo-frame>), turbo_frame_tag(record, "part")
    assert_dom_equal %(<turbo-frame id="article_#{@held.id}" target="#{named}"></turbo-frame>), turbo_frame_tag(@held, target: named)
    subject = "tray"
    held_held = "x"
    assert_dom_equal %(<turbo-frame id="tray" class="x" target="article_#{@held.id}"></turbo-frame>), turbo_frame_tag(subject, class: held_held, target: dom_id(@held))
    @item = "outer"
    assert_dom_equal %(<turbo-frame id="tray">outer</turbo-frame>), turbo_frame_tag("tray") { ["in"].map { |held_item| @item }.join }
    [1, 2].each { |n| assert_dom_equal %(<turbo-frame id="n_#{n}"></turbo-frame>), turbo_frame_tag("n", n) }
  end

  test "a source" do
    signed = Turbo::StreamsChannel.signed_stream_name("messages")
    assert_dom_equal %(<turbo-cable-stream-source channel="GivenChannel" signed-stream-name="#{signed}" data-n="1"></turbo-cable-stream-source>),
      turbo_stream_from("messages", channel: GivenChannel, data: { n: 1 })
    assert_raises(ArgumentError) { turbo_stream_from("", nil) }
  end

  test "a stream" do
    assert_dom_equal %(<turbo-stream action="update" target="t"><template><i>x</i></template></turbo-stream>), turbo_stream.update("t") { tag.i("x") }
    assert_dom_equal %(<turbo-stream request-id="r" action="refresh"></turbo-stream>), Turbo.with_request_id("r") { turbo_stream.refresh }
  end

  def named
    "_top"
  end
end
"##,
    )
}
