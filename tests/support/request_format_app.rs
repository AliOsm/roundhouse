//! The format a request asks for, set, sent by an XMLHttpRequest and named by an extension, as Rails 8.1.4 answers:
//! `TEST` passes unchanged in the same app under Rails.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/feeds_controller_test.rb";

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  get \"/feeds/forced(.:format)\", to: \"feeds#forced\"\n  get \"/feeds/list(.:format)\", to: \"feeds#list\"\n  get \"/feeds/asks(.:format)\", to: \"feeds#asks\"\n  get \"/feeds/missing(.:format)\", to: \"feeds#missing\"\n",
        )
        .write(
            "app/controllers/feeds_controller.rb",
            r##"class FeedsController < ApplicationController
  before_action :force_json, only: :forced
  rescue_from ActionController::UnknownFormat do
    request.format = :html
    respond_to do |format|
      format.any { render plain: "no such page", status: :not_found }
    end
  end

  def forced
    respond_to do |format|
      format.html { render plain: "html" }
      format.json { render json: { forced: request.format == :json, asked: request.format.json? } }
    end
  end

  def list
    respond_to do |format|
      format.json { render json: { list: 1 } }
    end
  end

  def asks
    render plain: [request.format.html?, request.format.json?, request.format.csv?, request.format.to_s].join(",")
  end

  def missing
    respond_to do |format|
      format.csv { head :ok }
    end
  end

  private

  def force_json
    request.format = :json
  end
end
"##,
        )
        .write(
            TEST,
            r##"require "test_helper"

class FeedsControllerTest < ActionDispatch::IntegrationTest
  test "a format the controller sets" do
    get "/feeds/forced"
    assert_equal "{\"forced\":true,\"asked\":true}", response.body
    get "/feeds/forced.csv"
    assert_equal "{\"forced\":true,\"asked\":true}", response.body
    get "/feeds/forced", headers: { "Accept" => "text/html" }
    assert_equal "{\"forced\":true,\"asked\":true}", response.body
    get "/feeds/missing.xml"
    assert_response :not_found
    assert_equal "no such page", response.body
  end

  test "an XMLHttpRequest's list is read with a star in it" do
    sent = { "Accept" => "application/json, text/javascript, */*; q=0.01" }
    get "/feeds/list", headers: sent.merge("X-Requested-With" => "XMLHttpRequest")
    assert_response :success
    assert_equal "{\"list\":1}", response.body
    get "/feeds/list", headers: { "Accept" => "text/javascript, text/html, application/xml, text/xml, */*", "X-Requested-With" => "XMLHttpRequest" }
    assert_response :success
    get "/feeds/list", headers: sent
    assert_response :not_found
  end

  test "a format an extension names" do
    get "/feeds/asks"
    assert_equal "true,false,false,text/html", response.body
    get "/feeds/asks.csv"
    assert_equal "false,false,true,text/csv", response.body
    get "/feeds/asks.md"
    assert_equal "false,false,false,text/markdown", response.body
    get "/feeds/asks.json"
    assert_equal "false,true,false,application/json", response.body
  end
end
"##,
        )
}
