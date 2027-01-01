//! `html_safe` text as a link's label, a tag's content and one side of a condition. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/controllers/shelves_controller_test.rb";

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/shelves\", to: \"shelves#index\"\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"shelves\" do |t|\n    t.string \"name\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/shelf.rb", "class Shelf < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/shelves_controller.rb", "class ShelvesController < ApplicationController\n  def index\n    @back = \"/back?a=1&b=2\"\n  end\nend\n")
        .write("app/helpers/shelves_helper.rb", HELPER)
        .write("app/views/shelves/index.html.erb", INDEX)
        .write(TEST, ANSWERS)
}

const INDEX: &str = r##"<p>a<%= link_to "&laquo; <b>".html_safe, params[:url], rel: "prev" %></p>
<p>b<%= link_to "<i>", params[:url], rel: "prev" %></p>
<p>c<%= params[:on] ? link_to("on", "/on") : "&ndash;".html_safe %></p>
<p>d<%= if params[:on] then "<b>on</b>".html_safe elsif params[:name] then "<i>off</i>".html_safe end %></p>
<p>e<%= content_tag :b, (params[:on] ? "<u>on</u>".html_safe : params[:name]), id: params[:id] %></p>
<p>f<%= link_to((params[:on] ? "&uarr;".html_safe : params[:name]), @back) %></p>
<p>g<%= link_to_unless params[:on], "&darr;".html_safe, @back, class: params[:id] %></p>
<p>h<%= content_tag :b, (params[:on] ? params[:id] : params[:name]) %></p>
<p>i<%= link_to_if params[:on], (params[:id] ? "&para;".html_safe : params[:name]), @back %></p>
<p>j<%= link_to((params[:on] ? (label = "&uarr;".html_safe) : (label = "&darr;".html_safe)), @back) %><% label = params[:name] %><%= params[:on] ? label : "<i>off</i>".html_safe %></p>
<p>k<%= params[:on] ? link_to((params[:id] ? "&uarr;".html_safe : params[:name]), "/a") : link_to((params[:id] ? "&darr;".html_safe : params[:name]), "/b") %></p>
<p>l<%= params[:on] ? link_to((params[:url] ? "&uarr;".html_safe : params[:name]), "/a") : "&ndash;".html_safe %></p>
<p>m<%= link_to((params[:on] ? ((f = -> { "<b>s</b>".html_safe }); "<b>on</b>".html_safe) : "off".html_safe), "/") %><% f = -> { params[:name] } %><%= params[:on] ? f.call : "<i>x</i>".html_safe %></p>
<p>n<% kept = "old" %><%= link_to(params[:on] ? (kept = "<b>on</b>".html_safe) : "off", "/") %></p>
<p>o<% kept = "<old>" %><%= link_to(params[:on] ? (kept = "<b>on</b>".html_safe) : kept, "/") %></p>
<p>p<%= marked(params[:on], params[:name]) %></p>
<p>q<%= rewritten(params[:on], params[:name]) %></p>
<p>r<%= rewritten_after(params[:on], params[:name]) %></p>
"##;

const HELPER: &str = r##"module ShelvesHelper
  def marked(on, name)
    if on
      label = "<b>on</b>".html_safe
    else
      label, _rest = [name, "x"]
    end
    content_tag(:i, label)
  end

  def rewritten(on, name)
    label = name
    rewrite = -> { label = name }
    if on
      label = "<b>on</b>".html_safe
    else
      rewrite.call
    end
    content_tag(:i, label)
  end

  def rewritten_after(on, name)
    label = "<b>on</b>".html_safe
    rewrite = -> { label = name }
    rewrite.call unless on
    label
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class ShelvesControllerTest < ActionDispatch::IntegrationTest
  def shown
    response.body.scan(/<p>(.*?)<\/p>/m).flatten
  end

  test "one side" do
    get "/shelves", params: { url: "/x?a=1&b=2", on: "1", id: "k<", name: "<n>" }
    assert_equal [
      'a<a rel="prev" href="/x?a=1&amp;b=2">&laquo; <b></a>',
      'b<a rel="prev" href="/x?a=1&amp;b=2">&lt;i&gt;</a>',
      'c<a href="/on">on</a>',
      'd<b>on</b>',
      'e<b id="k&lt;"><u>on</u></b>',
      'f<a href="/back?a=1&amp;b=2">&uarr;</a>',
      'g&darr;',
      'h<b>k&lt;</b>',
      'i<a href="/back?a=1&amp;b=2">&para;</a>',
      'j<a href="/back?a=1&amp;b=2">&uarr;</a>&lt;n&gt;',
      'k<a href="/a">&uarr;</a>',
      'l<a href="/a">&uarr;</a>',
      'm<a href="/"><b>on</b></a>&lt;n&gt;',
      'n<a href="/"><b>on</b></a>',
      'o<a href="/"><b>on</b></a>',
      'p<i><b>on</b></i>',
      'q<i><b>on</b></i>',
      'r<b>on</b>'
    ], shown
  end

  test "the other" do
    get "/shelves", params: { url: "/x", name: "<n>" }
    assert_equal [
      'a<a rel="prev" href="/x">&laquo; <b></a>',
      'b<a rel="prev" href="/x">&lt;i&gt;</a>',
      'c&ndash;',
      'd<i>off</i>',
      'e<b>&lt;n&gt;</b>',
      'f<a href="/back?a=1&amp;b=2">&lt;n&gt;</a>',
      'g<a href="/back?a=1&amp;b=2">&darr;</a>',
      'h<b>&lt;n&gt;</b>',
      'i&lt;n&gt;',
      'j<a href="/back?a=1&amp;b=2">&darr;</a><i>off</i>',
      'k<a href="/b">&lt;n&gt;</a>',
      'l&ndash;',
      'm<a href="/">off</a><i>x</i>',
      'n<a href="/">off</a>',
      'o<a href="/">&lt;old&gt;</a>',
      'p<i>&lt;n&gt;</i>',
      'q<i>&lt;n&gt;</i>',
      'r&lt;n&gt;'
    ], shown
  end
end
"##;
