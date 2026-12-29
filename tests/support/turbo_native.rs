//! `Turbo::Native::Navigation` as an app calls it: the redirect a native app is sent, the one a browser is, and what a view
//! and a helper see. The answers are turbo-rails 2.0.23's under Rails 8.1.4.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/trays_controller_test.rb";

pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  resources :trays, only: %i[show create]\n")
        .write(
            "app/controllers/trays_controller.rb",
            r##"class TraysController < ApplicationController
  def show
    @tray_id = params[:id]
  end

  def create
    case params[:return_to]
    when "recede" then recede_or_redirect_to tray_url(id: 1)
    when "options" then refresh_or_redirect_to tray_url(id: 5), notice: "confirmed", native_params: { custom: 123 }
    when "back" then resume_or_redirect_back_or_to tray_url(id: 5)
    end
  end
end
"##,
        )
        .write(
            "app/helpers/trays_helper.rb",
            r##"module TraysHelper
  def shell_name
    hotwire_native_app? ? "in the app" : "in a browser"
  end
end
"##,
        )
        .write(
            "app/views/trays/show.html.erb",
            r##"<% if turbo_native_app? %>native<% else %>web<% end %> <%= @tray_id %> <%= shell_name %>
"##,
        )
        .write(
            "test/controllers/trays_controller_test.rb",
            r##"require "test_helper"

class TraysControllerTest < ActionDispatch::IntegrationTest
  NATIVE = { "User-Agent" => "MyApp iOS/3.0 Hotwire Native (build 13; iPad Air 2); iOS 9.3" }

  test "to" do
    post trays_url, params: { return_to: "recede" }
    assert_redirected_to tray_url(id: 1)
    post trays_url, params: { return_to: "recede" }, headers: NATIVE
    assert_redirected_to turbo_recede_historical_location_url
  end

  test "options" do
    post trays_url, params: { return_to: "options" }
    assert_redirected_to tray_url(id: 5)
    post trays_url, params: { return_to: "options" }, headers: NATIVE
    assert_redirected_to turbo_refresh_historical_location_url(notice: "confirmed", custom: 123)
  end

  test "back" do
    post trays_url, params: { return_to: "back" }
    assert_redirected_to tray_url(id: 5)
    post trays_url, params: { return_to: "back" }, headers: { "Referer" => "http://www.example.com/articles" }
    assert_redirected_to "http://www.example.com/articles"
    post trays_url, params: { return_to: "back" }, headers: NATIVE
    assert_redirected_to turbo_resume_historical_location_url
  end

  test "pages" do
    get turbo_refresh_historical_location_url
    assert_response :ok
    assert_equal "text/html; charset=utf-8", response.content_type
    assert_equal "Refreshing…", response.body
    get tray_url(id: 3)
    assert_match(/web 3 in a browser/, response.body)
    get tray_url(id: 3), headers: NATIVE
    assert_match(/native 3 in the app/, response.body)
  end
end
"##,
        )
}

/// The id a browser sends with its request, on the refreshes the request causes.
pub const REFRESH_TEST: &str = "test/controllers/refreshes_controller_test.rb";

pub fn refreshes() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  resources :refreshes, only: :create\n")
        .write(
            "app/controllers/refreshes_controller.rb",
            r##"class RefreshesController < ApplicationController
  skip_forgery_protection

  def create
    article = Article.first
    Turbo::StreamsChannel.broadcast_refresh_to "r"
    article.broadcast_refresh_to "r"
    article.broadcast_refresh_later_to "r"
    Turbo::StreamsChannel.broadcast_refresh_to "r", request_id: nil
    Turbo.with_request_id("inner") { Turbo::StreamsChannel.broadcast_refresh_to "r" }
    Turbo.with_request_id(nil) { Turbo::StreamsChannel.broadcast_refresh_to "r" }
    Turbo::StreamsChannel.broadcast_refresh_to "d", request_id: "\u00A0 ", data: { controller: "example" }, some_key: 1
    render plain: Turbo.current_request_id.to_s
  end
end
"##,
        )
        .write(
            "test/controllers/refreshes_controller_test.rb",
            r##"require "test_helper"

class RefreshesControllerTest < ActionDispatch::IntegrationTest
  include ActionCable::TestHelper
  include ActiveJob::TestHelper

  test "the id a browser sends" do
    post refreshes_url, headers: { "X-Turbo-Request-Id" => "q<1" }
    assert_equal "q<1", response.body
    assert_equal "", Turbo.current_request_id.to_s
    perform_enqueued_jobs
    named = %(<turbo-stream request-id="q&lt;1" action="refresh"></turbo-stream>)
    assert_equal [
      named, named, %(<turbo-stream action="refresh"></turbo-stream>),
      %(<turbo-stream request-id="inner" action="refresh"></turbo-stream>), %(<turbo-stream action="refresh"></turbo-stream>), named
    ], broadcasts("r").map { |sent| JSON.parse(sent) }
    assert_equal [%(<turbo-stream data-controller="example" some_key="1" action="refresh"></turbo-stream>)],
      broadcasts("d").map { |sent| JSON.parse(sent) }
  end

  test "an id a raise clears, and one given before the request" do
    assert_raise "the block's own" do
      Turbo.with_request_id("raised") { raise "the block's own" }
    end
    assert_nil Turbo.current_request_id
    Turbo.current_request_id = nil
    post refreshes_url, headers: { "X-Turbo-Request-Id" => "q2" }
    assert_equal "q2", response.body
  end

  test "a request with none" do
    post refreshes_url
    assert_equal "", response.body
    assert_equal %(<turbo-stream action="refresh"></turbo-stream>), JSON.parse(broadcasts("r").first)
  end
end
"##,
        )
}

pub const PREDICATES_TEST: &str = "test/controllers/desks_controller_test.rb";

/// In a filter's guards and a concern, by the controller's own answer where it has one, with every argument worked out.
pub fn predicates() -> emit_and_run::Overlay {
    overlay()
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  resources :desks, only: :index\n  resources :own_desks, only: :index\n")
        .write("app/controllers/concerns/shelled.rb", "module Shelled\n  def shell\n    turbo_native_app? ? \"app\" : \"web\"\n  end\nend\n")
        .write(
            "app/controllers/desks_controller.rb",
            r##"class DesksController < ApplicationController
  include Shelled

  before_action :mark, if: :turbo_native_app?
  before_action :note, unless: -> { hotwire_native_app? }

  def index
    recede_or_redirect_to counted_url, status: counted_status, native_params: nil
    response.headers["X-Seen"] = [@marked, @noted, shell, @count].compact.join(" ")
  end

  private

  def mark = @marked = "marked"
  def note = @noted = "noted"

  def counted_url
    @count = @count.to_i + 1
    articles_url
  end

  def counted_status
    @count = @count.to_i + 1
    :see_other
  end
end
"##,
        )
        .write(
            "app/controllers/own_desks_controller.rb",
            "class OwnDesksController < DesksController\n  private\n\n  def turbo_native_app?\n    params[:native] == \"1\"\n  end\nend\n",
        )
        .write(
            "test/controllers/desks_controller_test.rb",
            r##"require "test_helper"

class DesksControllerTest < ActionDispatch::IntegrationTest
  NATIVE = { "User-Agent" => "MyApp Turbo Native" }

  test "guards, a concern and the arguments" do
    get desks_url
    assert_redirected_to articles_url
    assert_equal "noted web 2", response.headers["X-Seen"]
    assert_response :see_other
    get desks_url, headers: NATIVE
    assert_redirected_to turbo_recede_historical_location_url
    assert_equal "marked app 2", response.headers["X-Seen"]
  end

  test "an answer of its own" do
    get own_desks_url(native: 1)
    assert_redirected_to turbo_recede_historical_location_url
    assert_equal "marked noted app 2", response.headers["X-Seen"]
    get own_desks_url, headers: NATIVE
    assert_redirected_to articles_url
    assert_equal "web 2", response.headers["X-Seen"]
  end
end
"##,
        )
}
