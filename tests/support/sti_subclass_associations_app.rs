//! `has_many` and `has_one` in a subclass of a concrete model: the key named after the subclass, the `as:` type after the
//! model, and a `dependent:` that acts for the subclass's records alone, however they were loaded. Expected: Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/photo.rb", "class Photo < ApplicationRecord\n  before_destroy { throw :abort if name == \"kept\" }\nend\n")
        .write("app/models/upload.rb", "class Upload < ApplicationRecord\nend\n")
        .write("app/models/seat.rb", "class Seat < ApplicationRecord\nend\n")
        .write("app/models/item.rb", "class Item < ApplicationRecord\nend\n")
        .write("app/models/ticket_item.rb", "class TicketItem < Item\n  has_many :photos, dependent: :destroy\n  has_many :uploads, as: :owner, dependent: :delete_all\n  has_one :seat, dependent: :destroy\nend\n")
        .write("app/models/vip_item.rb", "class VipItem < TicketItem\nend\n")
        .write("app/models/plain_item.rb", "class PlainItem < Item\nend\n")
        .write("app/models/loose_item.rb", "class LooseItem < Item\n  has_many :notes, class_name: \"Photo\", foreign_key: :item_id, dependent: :nullify\n  has_one :pass, class_name: \"Upload\", as: :owner, dependent: :nullify\nend\n")
        .write("app/models/item_run.rb", RUN)
}

const SCHEMA: &str = r#"ActiveRecord::Schema.define(version: 1) do
  create_table "items" do |t|
    t.string "type"
    t.string "name"
  end
  create_table "photos" do |t|
    t.integer "ticket_item_id"
    t.integer "item_id"
    t.string "name"
  end
  create_table "uploads" do |t|
    t.string "owner_type"
    t.integer "owner_id"
    t.string "name"
  end
  create_table "seats" do |t|
    t.integer "ticket_item_id"
  end
end
"#;

const RUN: &str = r#"class ItemRun
  def self.lines
    ticket = TicketItem.create!(name: "t")
    ticket.photos.create!(name: "p")
    ticket.uploads.create!(name: "u")
    ticket.create_seat!
    vip = VipItem.create!(name: "v")
    vip.photos.create!(name: "vp")
    lines = [Photo.order(:id).pluck(:ticket_item_id) == [ticket.id, vip.id], Upload.first.owner_type, ticket.photos.map(&:name), VipItem.find(vip.id).photos.count]
    plain = PlainItem.create!(name: "q")
    Photo.create!(name: "same id", ticket_item_id: plain.id)
    Upload.create!(name: "same id", owner_type: "Item", owner_id: plain.id)
    Seat.create!(ticket_item_id: plain.id)
    Item.find(plain.id).destroy
    lines << [Photo.count, Upload.count, Seat.count]
    Item.find(ticket.id).destroy
    vip.destroy
    lines << [Photo.pluck(:name), Upload.pluck(:name), Seat.count]
    loose = LooseItem.create!(name: "l")
    loose.notes.create!(name: "n")
    Upload.create!(name: "pass", owner_type: "Item", owner_id: loose.id)
    loose.destroy
    lines << Photo.where(name: "n").pluck(:item_id) << Upload.where(name: "pass").pluck(:owner_id, :owner_type)
    held = TicketItem.create!(name: "h")
    held.photos.create!(name: "kept")
    lines << [Item.find(held.id).destroy == false, Item.exists?(held.id), Photo.where(name: "kept").count]
  end
end
"#;

pub const SCRIPT: &str = r#"got = ItemRun.lines
want = [true, "Item", ["p"], 1, [3, 2, 2], [["same id"], ["same id"], 1], [nil], [[nil, nil]], [true, true, 1]]
raise got.inspect unless got == want
puts "subclass associations passed"
"#;
