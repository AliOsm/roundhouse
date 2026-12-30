//! `form_with model: [:admin, @card.loan, @card]`: a parent reached through an association, in the list or in a local that
//! holds it. Expected URLs, methods, names and values: Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", ROUTES)
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/reader.rb", "class Reader < ApplicationRecord\nend\n")
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\n  belongs_to :owner, class_name: \"Reader\"\n  has_many :cards\nend\n")
        .write("app/models/card.rb", "class Card < ApplicationRecord\n  belongs_to :loan, optional: true\nend\n")
        .write("app/models/billing.rb", "module Billing\n  def self.table_name_prefix\n    \"billing_\"\n  end\nend\n")
        .write("app/models/billing/invoice.rb", "class Billing::Invoice < ApplicationRecord\nend\n")
        .write("app/models/paper.rb", "class Paper < ApplicationRecord\nend\n")
        .write("app/models/papers/map.rb", "class Papers::Map < Paper\nend\n")
        .write("app/models/bill.rb", "class Bill < ApplicationRecord\n  belongs_to :invoice, class_name: \"Billing::Invoice\"\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", CONTROLLER)
        .write("app/views/loans/new.html.erb", PAGE)
        .write(TEST, REQUESTS)
}

pub const TEST: &str = "test/controllers/loans_controller_test.rb";

const ROUTES: &str = r##"Rails.application.routes.draw do
  resources :billing_invoices
  resources :papers
  resources :papers_maps
  resources :cards
  resources :loans do
    resources :cards
  end
  namespace :admin do
    resources :loans do
      resources :cards
    end
    resources :billing_invoices
    resources :papers
    resources :papers_maps
    resources :cards
    resources :readers do
      resources :loans
    end
  end
end
"##;

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "readers" do |t|
    t.string "name"
  end

  create_table "loans" do |t|
    t.string "name"
    t.integer "owner_id"
  end

  create_table "billing_invoices" do |t|
    t.string "name"
  end

  create_table "papers" do |t|
    t.string "name"
    t.string "type"
  end

  create_table "bills" do |t|
    t.integer "invoice_id"
  end

  create_table "cards" do |t|
    t.string "tag1"
    t.integer "loan_id"
  end
end
"##;

const CONTROLLER: &str = r##"class LoansController < ApplicationController
  def new
    reader = Reader.create!(id: 2, name: "r")
    loan = Loan.create!(id: 3, name: "n", owner: reader)
    @card = Card.create!(id: 7, tag1: "a", loan: loan)
    @blank = Card.new
    @lone = Card.create!(id: 8, tag1: "l")
    Papers::Map.create!(id: 9, name: "m")
    @sheet = Paper.find(9)
    @other = Loan.create!(id: 4, name: "o", owner: reader)
    @bill = Bill.create!(invoice: Billing::Invoice.create!(id: 5, name: "i"))
  end
end
"##;

const PAGE: &str = r##"<%= form_with model: [@card.loan, @card] do |f| %><%= f.text_field :tag1 %><% end %>
<%= form_with model: [:admin, @card.loan, @card] do |f| %><%= f.text_field :tag1 %><% end %>
<%= form_with model: [:admin, @card.loan.owner, @card.loan] do |f| %><%= f.text_field :name %><% end %>
<%= form_with model: [@card.loan, @blank] do |f| %><%= f.text_field :tag1 %><% end %>
<%= form_with model: [:admin, @card.loan] do |f| %><%= f.text_field :name %><% end %>
<% route = [:admin, @card.loan, @card] %><%= form_with model: route, method: :patch do |f| %><%= f.text_field :tag1 %><% end %>
<% held = [:admin, @card.loan, @card] %><% @card.loan = @other %><%= form_with model: held do |f| %><%= f.text_field :tag1 %><% end %>
<% made = [:admin, @card.loan, @card.loan.cards.build(tag1: "b")] %><%= form_with model: made do |f| %><%= f.text_field :tag1 %><% end %><p><%= @other.cards.size %></p>
<%= form_with model: [:admin, @bill.invoice] do |f| %><%= f.text_field :name %><% end %>
<% either = [:admin, @card] %><% if @card.loan.present? %><% either = [:admin, @card.loan, @card] %><% end %><%= form_with model: either do |f| %><%= f.text_field :tag1 %><% end %>
<% bill = [:admin, @bill.invoice] %><%= form_with model: bill do |f| %><%= f.text_field :name %><% end %>
<% fresh = [:admin, Card.new(tag1: "z")] %><%= form_with model: fresh do |f| %><%= f.text_field :tag1 %><% end %>
<%= form_with model: [:admin, Card.new] do |f| %><%= f.text_field :tag1 %><% end %>
<%= form_with model: [@other] do |f| %><%= f.text_field :name %><% end %>
<%= form_for [@blank], url: "/made" do |f| %><%= f.text_field :tag1 %><% end %>
<%= form_with model: [@card.loan], url: "/made" do |f| %><%= f.text_field :name %><% end %>
<%= form_with model: [@bill.invoice] do |f| %><%= f.text_field :name %><% end %>
<%= form_with model: [@other.cards.build(tag1: "c")] do |f| %><%= f.text_field :tag1 %><% end %><p><%= @other.cards.size %></p>
<% if @card.loan %><%= form_with model: [Loan.create!(name: "p", owner: @card.loan.owner), @card], url: "/made" do |f| %><%= f.text_field :tag1 %><% end %><% end %><p><%= Loan.count %></p>
<%= form_with model: [@lone.loan, @lone] do |f| %><%= f.text_field :tag1 %><% end %>
<%= form_with model: [:admin, @lone.loan, @lone] do |f| %><%= f.text_field :tag1 %><% end %>
<%= form_with model: [@lone.loan, Card.new] do |f| %><%= f.text_field :tag1 %><% end %>
<%= form_with model: [Paper.find(9)], scope: :paper do |f| %><%= f.text_field :name %><% end %>
<%= form_with model: [:admin, Paper.find(9)], scope: :paper do |f| %><%= f.text_field :name %><% end %>
<%= form_with model: [@card.loan], scope: :custom do |f| %><%= f.text_field :name %><% end %>
<%= form_with model: [:admin, @other], scope: :custom do |f| %><%= f.text_field :name %><% end %>
<%= form_with model: [:admin, @sheet], scope: :paper do |f| %><%= f.text_field :name %><% end %>
"##;

const REQUESTS: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  WANT = [
    ["/loans/3/cards/7", "patch", "card[tag1]", "a"],
    ["/admin/loans/3/cards/7", "patch", "card[tag1]", "a"],
    ["/admin/readers/2/loans/3", "patch", "loan[name]", "n"],
    ["/loans/3/cards", "", "card[tag1]", ""],
    ["/admin/loans/3", "patch", "loan[name]", "n"],
    ["/admin/loans/3/cards/7", "patch", "card[tag1]", "a"],
    ["/admin/loans/3/cards/7", "patch", "card[tag1]", "a"],
    ["/admin/loans/4/cards", "", "card[tag1]", "b"],
    ["/admin/billing_invoices/5", "patch", "billing_invoice[name]", "i"],
    ["/admin/loans/4/cards/7", "patch", "card[tag1]", "a"],
    ["/admin/billing_invoices/5", "patch", "billing_invoice[name]", "i"],
    ["/admin/cards", "", "card[tag1]", "z"],
    ["/admin/cards", "", "card[tag1]", ""],
    ["/loans/4", "patch", "loan[name]", "o"],
    ["/made", "", "card[tag1]", ""],
    ["/made", "patch", "loan[name]", "o"],
    ["/billing_invoices/5", "patch", "billing_invoice[name]", "i"],
    ["/cards", "", "card[tag1]", "c"],
    ["/made", "patch", "card[tag1]", "a"],
    ["/cards/8", "patch", "card[tag1]", "l"],
    ["/admin/cards/8", "patch", "card[tag1]", "l"],
    ["/cards", "", "card[tag1]", ""],
    ["/papers_maps/9", "patch", "paper[name]", "m"],
    ["/admin/papers_maps/9", "patch", "paper[name]", "m"],
    ["/loans/4", "patch", "custom[name]", "o"],
    ["/admin/loans/4", "patch", "custom[name]", "o"],
    ["/admin/papers_maps/9", "patch", "paper[name]", "m"],
  ]

  test "the forms" do
    get "/loans/new"
    assert_response :success
    forms = response.body.scan(/<form.*?<\/form>/m).map do |form|
      field = form[/<input[^>]*type="text"[^>]*>/].to_s
      verb = form[/<input[^>]*name="_method"[^>]*>/].to_s
      [form[/action="([^"]*)"/, 1].to_s, verb[/value="([^"]*)"/, 1].to_s, field[/name="([^"]*)"/, 1].to_s, field[/value="([^"]*)"/, 1].to_s]
    end
    assert_equal WANT, forms
    assert_equal %w[1 2 3], response.body.scan(/<p>(\d+)<\/p>/).flatten
  end
end
"##;
