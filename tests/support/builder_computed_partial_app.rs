//! A form's builder handed to a partial whose name the template puts together. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :books, only: [:edit, :update]\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/book.rb", "class Book < ApplicationRecord\n  has_many :slips\n  accepts_nested_attributes_for :slips\nend\n")
        .write("app/models/slip.rb", "class Slip < ApplicationRecord\n  belongs_to :book\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/books_controller.rb", CONTROLLER)
        .write("app/views/books/edit.html.erb", "<%= form_with model: @book do |f| %>\n  <%= render \"books/title/#{@book.kind}\", form: f %>\n  <%= render partial: \"books/title/#{@prefix}note\" %>\n  <% @book.slips.each_with_index do |slip, i| %>\n    <%= f.fields_for :slips, slip, child_index: i do |slip_form| %>\n      <%= render \"books/slips/#{slip.kind}\", slip_form: slip_form, place: i %>\n    <% end %>\n  <% end %>\n<% end %>\n")
        .write("app/views/books/title/_long.html.erb", "<%= form.text_area :title %>\n")
        .write("app/views/books/title/_short.html.erb", "<%= form.text_field :title %>\n")
        .write("app/views/books/slips/_line.html.erb", "<%= slip_form.text_field :note, class: \"line-#{place}\" %>\n<%= slip_form.hidden_field :kind, value: slip_form.object.kind %>\n")
        .write("app/views/books/slips/_mark.html.erb", "<%= slip_form.check_box :note, { id: \"#{slip_form.object_name}_mark\" }, \"y\", \"n\" %>\n")
        .write("app/views/books/title/_note.html.erb", "<i>plain</i>\n")
        .write("app/views/books/title/_footnote.html.erb", "<i>foot</i>\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/controllers/books_controller_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "books" do |t|
    t.string "title"
    t.string "kind"
  end

  create_table "slips" do |t|
    t.integer "book_id"
    t.string "kind"
    t.string "note"
  end
end
"##;

const CONTROLLER: &str = r##"class BooksController < ApplicationController
  def edit
    @book = Book.find(params[:id])
    @prefix = params[:prefix].to_s
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class BooksControllerTest < ActionDispatch::IntegrationTest
  test "each partial writes the fields of the builder it is handed" do
    book = Book.create!(title: "T", kind: "short")
    Slip.create!(book_id: book.id, kind: "line", note: "a")
    Slip.create!(book_id: book.id, kind: "mark", note: "y")
    get "/books/#{book.id}/edit"
    assert_select "input[type=text][name='book[title]'][value=T]", 1
    assert_select "textarea", 0
    assert_select "input[type=text].line-0[name='book[slips_attributes][0][note]'][value=a]", 1
    assert_select "input[type=hidden][name='book[slips_attributes][0][kind]'][value=line]", 1
    assert_select "input[type=checkbox][name='book[slips_attributes][1][note]'][value=y][checked=checked]", 1
    assert_select "input[type=hidden][name='book[slips_attributes][1][id]']", 1
    assert_select "i", text: "plain", count: 1
    book.update!(kind: "long")
    get "/books/#{book.id}/edit?prefix=foot"
    assert_select "i", text: "foot", count: 1
    assert_select "textarea[name='book[title]']", 1
  end
end
"##;
