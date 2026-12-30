//! A stream's target that the request gives, which Rails' tag builder escapes. The answers are turbo-rails 2.0.23's.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/slots_controller_test.rb";

pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  resources :slots, only: %i[index create]\n")
        .write(
            "app/controllers/slots_controller.rb",
            "class SlotsController < ApplicationController\n  def index\n  end\n\n  def create\n    Article.first.broadcast_append_to \"slots\", target: \"slot_#{params[:slot]}\", html: \"x\"\n    Turbo::StreamsChannel.broadcast_remove_to \"channel\", target: \"slot_#{params[:slot]}\"\n    head :ok\n  end\nend\n",
        )
        .write("app/views/slots/_row.html.erb", "<b>row</b>\n")
        .write(
            "app/views/slots/index.html.erb",
            r##"<%= turbo_stream.append(params[:slot], "a") %>
<%= turbo_stream.update(params[:slot]) do %>b<% end %>
<%= turbo_stream.replace "s_#{params[:slot]}", partial: "slots/row" %>
<%= turbo_stream.remove params[:slot] %>
<%= turbo_stream.remove "a&b" %>
<%= turbo_stream.remove h(params[:slot]) %>
<%= turbo_stream.remove dom_id(Article.new, params[:slot]) %>
"##,
        )
        .write(
            TEST,
            r##"require "test_helper"

class SlotsControllerTest < ActionDispatch::IntegrationTest
  include ActionCable::TestHelper

  GIVEN = %(x"><script>)
  SAFE = "x&quot;&gt;&lt;script&gt;"

  test "in a view" do
    get slots_url(slot: GIVEN)
    assert_includes response.body, %(<turbo-stream action="append" target="#{SAFE}"><template>a</template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="update" target="#{SAFE}"><template>b</template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="replace" target="s_#{SAFE}"><template><b>row</b>\n</template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="remove" target="#{SAFE}"></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="remove" target="a&amp;b"></turbo-stream>)
    assert_equal 2, response.body.scan(%(action="remove" target="#{SAFE}")).length
    assert_includes response.body, %(<turbo-stream action="remove" target="#{SAFE}_article"></turbo-stream>)
    assert_not_includes response.body, "<script>"
  end

  test "of a broadcast" do
    post slots_url, params: { slot: GIVEN }
    assert_equal [%(<turbo-stream action="append" target="slot_#{SAFE}"><template>x</template></turbo-stream>)],
      broadcasts("slots").map { |text| JSON.parse(text) }
    assert_equal [%(<turbo-stream action="remove" target="slot_#{SAFE}"></turbo-stream>)], broadcasts("channel").map { |text| JSON.parse(text) }
  end
end
"##,
        )
}
