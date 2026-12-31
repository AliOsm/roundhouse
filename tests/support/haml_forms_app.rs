//! HAML's rarer forms (attributes over several lines, `(…)` attributes, `&`/`!`/`==`, filters, a block closed by the line
//! after it). The test passes on Rails 8.1.4 with haml 7.5.2, whose newlines between tags it leaves out.

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/controllers/loans_controller_test.rb";

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", ROUTES)
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", CONTROLLER)
        .write("app/views/loans/index.html.haml", INDEX)
        .write(TEST, ANSWERS)
}

const ROUTES: &str = r##"Rails.application.routes.draw do
  get "/loans", to: "loans#index"
end
"##;

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "loans" do |t|
    t.string "name"
  end
end
"##;

const CONTROLLER: &str = r##"class LoansController < ApplicationController
  def index
    @n = 3
    @tag = "<i>"
    @loans = [1, 2]
  end
end
"##;

const INDEX: &str = r##"%h1 a
%a{ href: "/x",
  class: "y" } go
%h1 b
%i.info{ title: 'one two
three' }
%h1 c
%div{ "data-q": {
  a: 1, # it's one
  b: [2]
}.to_json }
  %b in
%h1 d
%i{ title: "a } b" } x
%h1 e
%p{
  title: "t",
  id: "i"
}= @n + 1
%h1 f
%ul
  - @loans.each do |loan|
  - days = loan * 2
  - late = days if days > 2
    %li= [loan, days, late].inspect
%h1 g
%a(href="/x" title="a b#{@n}") go
%b(title=@n) y
%i.k(lang="a"
  class="b") z
%u(href="/x"){ title: "t" } w
%h1 h
\= not code
\%p text
\\ two
\#{@n}
%h1 i
&nbsp;
& a < b
& #{@tag}
! <b>#{@tag}</b>
%h1 j
%p&= @tag
%p!= @tag
%p& #{@tag}
%p! #{@tag}
&= @tag
!= @tag
%h1 k
%p== n #{@tag}
== n #{@tag}
!== n #{@tag}
%h1 l
%p= [1, |
  2, |
  3].inspect |
%b x
%h1 m
:plain
  a <b>
  %p #{@tag}
%b x
%h1 n
:javascript
  var a = "#{@n}";

  if (a) {
    b("<i>");
  }
%b x
%h1 o
:css
  a { b: c }
:escaped
  a <b>
%h1 p
/ hi there
/
  %i y
/[if IE]
  %i z
%h1 q
.md:flex.a@b x
!!! XML
%br/
%h1 r
:ruby
  t = <<~T
    a
      b
  T
%pre= t.inspect
"##;

const ANSWERS: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  test "each form" do
    get "/loans"
    assert_response :success
    forms = response.body.gsub(/\s*\n\s*/, "").split("<h1>").drop(1)
    assert_equal [
      'a</h1><a class="y" href="/x">go</a>',
      'b</h1><i class="info" title="one twothree"></i>',
      'c</h1><div data-q="{&quot;a&quot;:1,&quot;b&quot;:[2]}"><b>in</b></div>',
      'd</h1><i title="a } b">x</i>',
      'e</h1><p id="i" title="t">4</p>',
      'f</h1><ul><li>[1, 2, nil]</li><li>[2, 4, 4]</li></ul>',
      'g</h1><a href="/x" title="a b3">go</a><b title="3">y</b><i class="k b" lang="a">z</i><u href="/x" title="t">w</u>',
      'h</h1>= not code%p text\\ two3',
      'i</h1>&nbsp;a < b&lt;i&gt;<b><i></b>',
      'j</h1><p>&lt;i&gt;</p><p><i></p><p>&lt;i&gt;</p><p><i></p>&lt;i&gt;<i>',
      'k</h1><p>n &lt;i&gt;</p>n &lt;i&gt;n <i>',
      'l</h1><p>[1, 2, 3]</p><b>x</b>',
      'm</h1>a <b>%p <i><b>x</b>',
      'n</h1><script>var a = "3";if (a) {b("<i>");}</script><b>x</b>',
      'o</h1><style>a { b: c }</style>a &lt;b&gt;',
      'p</h1><!-- hi there --><!--<i>y</i>--><!--[if IE]><i>z</i><![endif]-->',
      'q</h1><div class="md:flex a@b">x</div><br>',
      'r</h1><pre>&quot;a\\n  b\\n&quot;</pre>'
    ], forms
  end
end
"##;
