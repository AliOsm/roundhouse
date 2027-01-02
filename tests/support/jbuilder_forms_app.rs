//! jbuilder beyond a template's own statements: the settings an app makes for every template, a builder its Ruby makes, a cache, and an
//! object that is no record handed to `partial!`. The expected JSON is jbuilder 2.15.1's on Rails 8.1. Shared by
//! `emit_and_run::jbuilder_forms` (ruby) and `spinel_toolchain::jbuilder_forms` (the Spinel lane).

use super::emit_and_run;

pub const TEST: &str = "test/controllers/builders_controller_test.rb";

fn base() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "app/models/member.rb",
            r##"class Member
  include ActiveModel::Conversion
  attr_reader :name, :first_age

  def initialize(name, age)
    @name = name
    @first_age = age
  end

  def to_builder
    Jbuilder.new do |member|
      member.(self, :name, :first_age)
    end
  end

  def self.report
    Jbuilder.encode do |json|
      json.first_name "A"
      json.last_name nil
      json.list_of [1, 2] do |n|
        json.the_number n
      end
    end
  end

  def self.tally(counts)
    Jbuilder.encode do |json|
      json.counts counts do |name, count|
        json.name name
        json.count count
      end
    end
  end

  def self.stepwise
    j = Jbuilder.new
    j.first_name "A"
    j.nested_part { j.inner_key 1 }
    j.target!
  end
end
"##,
        )
        .write("app/controllers/builders_controller.rb", "class BuildersController < ApplicationController\n  def show\n    @member = Member.new(\"A\", 3)\n    @none = nil\n  end\n\n  def late\n  end\n\n  def days\n    @days = { \"mon\" => 2, \"tue\" => 3 }\n    @rows = [[\"a\", 1, \"x\"], [\"b\", 2]]\n  end\n\n  def totals\n    @days = { \"mon\" => 2, \"tue\" => 3 }\n  end\n\n  def seen\n    @viewer = params[:viewer].to_s\n    @members = [Member.new(\"#{@viewer} on visit #{params[:visit]}\", 1)]\n  end\n\n  def page\n    @member = Member.new(\"A\", 3)\n  end\n\n  def cached\n    @title = params[:title].to_s\n  end\nend\n")
        .write("app/views/members/_member.json.jbuilder", "json.extract! member, :name\njson.is_marked local_assigns.fetch(:marked, false)\n")
        .write(
            "app/views/builders/show.json.jbuilder",
            r##"json.first_name "A"
json.last_name nil
json.nested_part do
  json.inner_key 1
end
json.raw_hash({ some_key: 1 })
json.built_member @member.to_builder
json.the_member do
  json.partial! @member, marked: true
end
json.no_members do
  json.array! @none, partial: "members/member", as: :member
end
"##,
        )
        .write("app/views/builders/seen.json.jbuilder", "viewer = @viewer\njson.array! @members, partial: \"members/member\", as: :member, cached: ->(_member) { [\"member\", viewer] }\n")
        .write("app/views/builders/page.html.erb", "<script>window.member = <%= raw(Jbuilder.encode { |json| json.first_name @member.name; json.last_name nil }) %>;</script>\n<p><%= @member.to_builder.target! %></p>\n")
        .write("app/views/builders/cached.json.jbuilder", "json.cache_root! \"builders\" do\n  json.title @title\nend\n")
        .write("app/views/builders/totals.json.jbuilder", "json.array! @days do |day, count|\n  json.day day\n  json.count count\nend\n")
        .write(
            "app/views/builders/days.json.jbuilder",
            "json.days @days do |day, count|\n  json.day day.upcase\n  json.more count + 1 if count > 2\nend\njson.rows(@rows) do |name, size, note|\n  json.name name\n  json.size size\n  json.note note\nend\n",
        )
        .write("app/views/builders/late.json.jbuilder", "json.title \"t\"\njson.cache_root! \"late\" do\n  json.title \"u\"\nend\n")
        .edit(
            "config/routes.rb",
            "Rails.application.routes.draw do\n",
            "Rails.application.routes.draw do\n  get \"/builders/show\", to: \"builders#show\", defaults: { format: :json }\n  get \"/builders/days\", to: \"builders#days\", defaults: { format: :json }\n  get \"/builders/totals\", to: \"builders#totals\", defaults: { format: :json }\n  get \"/builders/page\", to: \"builders#page\"\n  get \"/builders/late\", to: \"builders#late\", defaults: { format: :json }\n  get \"/builders/seen\", to: \"builders#seen\", defaults: { format: :json }\n  get \"/builders/cached\", to: \"builders#cached\", defaults: { format: :json }\n",
        )
}

pub fn app() -> emit_and_run::Overlay {
    // Its own test environment caches, which the harness leaves to it.
    let caching = "Rails.application.configure do\n  config.enable_reloading = false\n  config.eager_load = false\n  config.consider_all_requests_local = true\n  config.action_controller.perform_caching = true\n  config.cache_store = :memory_store\nend\n";
    base().write("config/environments/test.rb", caching).write(
        TEST,
        r##"require "test_helper"

class BuildersControllerTest < ActionDispatch::IntegrationTest
  test "a template" do
    get "/builders/show"
    assert_equal '{"first_name":"A","last_name":null,"nested_part":{"inner_key":1},"raw_hash":{"some_key":1},"built_member":{"name":"A","first_age":3},"the_member":{"name":"A","is_marked":true},"no_members":[]}', response.body
  end

  test "a builder made in Ruby" do
    assert_equal '{"first_name":"A","last_name":null,"list_of":[{"the_number":1},{"the_number":2}]}', Member.report
    assert_equal '{"first_name":"A","nested_part":{"inner_key":1}}', Member.stepwise
    assert_equal '{"name":"B","first_age":4}', Member.new("B", 4).to_builder.target!
  end

  test "a block that takes its element apart" do
    get "/builders/days"
    assert_equal '{"days":[{"day":"MON"},{"day":"TUE","more":4}],"rows":[{"name":"a","size":1,"note":"x"},{"name":"b","size":2,"note":null}]}', response.body
    get "/builders/totals"
    assert_equal '[{"day":"mon","count":2},{"day":"tue","count":3}]', response.body
    assert_equal '{"counts":[{"name":"a","count":1},{"name":"b","count":2}]}', Member.tally({ "a" => 1, "b" => 2 })
  end

  test "a page that embeds its JSON" do
    get "/builders/page"
    assert_includes response.body, '<script>window.member = {"first_name":"A","last_name":null};</script>'
    assert_includes response.body, "<p>{&quot;name&quot;:&quot;A&quot;,&quot;first_age&quot;:3}</p>"
  end

  test "a cache keyed by a function tells its keys apart" do
    [["a", 1, "a on visit 1"], ["b", 2, "b on visit 2"], ["a", 3, "a on visit 1"]].each do |viewer, visit, name|
      get "/builders/seen", params: { viewer: viewer, visit: visit }
      assert_equal %([{"name":"#{name}","is_marked":false}]), response.body
    end
  end

  test "cache_root! where the controller does not cache" do
    ActionController::Base.perform_caching = false
    get "/builders/cached", params: { title: "a" }
    assert_equal '{"title":"a"}', response.body
    get "/builders/late"
    assert_equal '{"title":"u"}', response.body
  ensure
    ActionController::Base.perform_caching = true
  end
end
"##,
    )
}

pub fn formatted_app() -> emit_and_run::Overlay {
    base()
        .write("config/initializers/jbuilder.rb", "Jbuilder.ignore_nil\n")
        // Where jbuilder's README writes it.
        .write("config/environment.rb", "require_relative \"application\"\n\nRails.application.initialize!\n\nJbuilder.key_format camelize: :lower\n")
        .write(
            TEST,
            r##"require "test_helper"

class BuildersControllerTest < ActionDispatch::IntegrationTest
  test "the app's settings reach every template" do
    get "/builders/show"
    assert_equal '{"firstName":"A","nestedPart":{"innerKey":1},"rawHash":{"some_key":1},"builtMember":{"name":"A","firstAge":3},"theMember":{"name":"A","isMarked":true},"noMembers":[]}', response.body
  end

  test "and a cached template, cached or not" do
    get "/builders/cached", params: { title: nil }
    assert_equal '{"title":""}', response.body
    get "/builders/seen", params: { viewer: "a", visit: 1 }
    assert_equal '[{"name":"a on visit 1","isMarked":false}]', response.body
  end

  test "and a page that embeds its JSON" do
    get "/builders/page"
    assert_includes response.body, '<script>window.member = {"firstName":"A"};</script>'
  end

  test "and every builder made in Ruby" do
    assert_equal '{"firstName":"A","listOf":[{"theNumber":1},{"theNumber":2}]}', Member.report
    assert_equal '{"firstName":"A","nestedPart":{"innerKey":1}}', Member.stepwise
  end
end
"##,
        )
}
