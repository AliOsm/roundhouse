//! `where(owner: record).first_or_create` and `.first_or_initialize` give the new record the association's key and nothing
//! else. `find_or_create_by(owner: record)` gives it the record. Each answer is ActiveRecord 8.1.4's.

use super::emit_and_run;

const SCHEMA: &str = "ActiveRecord::Schema[8.1].define(version: 1) do
  create_table :owners do |t|
    t.string :name
    t.string :code
  end
  create_table :tickets do |t|
    t.string :name
    t.integer :owner_id
    t.integer :giver_id
    t.string :owner_code
    t.boolean :open, null: false, default: true
    t.boolean :seen, default: true
    t.string :subject_type
    t.integer :subject_id
  end
end
";

const TICKET: &str = "class Ticket < Owned
  belongs_to :giver, class_name: \"Owner\", optional: true
  belongs_to :subject, polymorphic: true, optional: true

  def self.seen(record, owner)
    [record.persisted?, record.owner_id == owner&.id, record.owner_id.nil?, owner&.persisted?, Owner.count].inspect
  end

  def self.created(owner)
    ticket = Ticket.where(owner: owner).first_or_create
    seen(ticket, owner)
  end

  def self.built(owner)
    ticket = Ticket.where(name: \"n\", owner: owner).first_or_initialize
    ticket.save
    seen(ticket, owner) + ticket.name.to_s
  end

  def self.given(giver)
    ticket = Ticket.where(giver: giver).first_or_create
    [ticket.giver_id == giver.id, ticket.giver_id.nil?, giver.persisted?].inspect
  end

  # An id, a list and a relation, whichever they are given.
  def self.of(giver)
    ticket = Ticket.where(giver: giver).first_or_create
    ticket.giver_id.inspect
  end

  def self.named(name)
    ticket = Ticket.where(name: name).first_or_initialize
    ticket.name.inspect
  end

  def self.opened(open)
    ticket = Ticket.where(open: open).first_or_initialize
    made = Ticket.where(open: open).first_or_create
    [ticket.open, Ticket.new(open: open).open, Ticket.find(made.id).open].inspect
  end

  def self.watched(seen)
    ticket = Ticket.where(seen: seen).first_or_initialize
    [ticket.seen, Ticket.new(seen: seen).seen].inspect
  end

  def self.about(subject)
    ticket = Ticket.where(subject: subject).first_or_create
    [ticket.subject_type, ticket.subject_id == subject.id, subject.persisted?].inspect
  end

  def self.found(giver)
    ticket = Ticket.find_or_create_by(giver: giver)
    [ticket.giver_id == giver.id, giver.persisted?].inspect
  end
end
";

const CODED: &str = "class Coded < ApplicationRecord
  self.table_name = \"tickets\"
  belongs_to :owner, foreign_key: :owner_code, primary_key: :code, optional: true

  def self.created(owner)
    coded = Coded.where(owner: owner).first_or_create
    [coded.owner_code, owner.persisted?].inspect
  end
end
";

const SCRIPT: &str = r##"Schema.statements.each { |sql| Db.exec(sql) }
bad = []
check = lambda do |name, want, &got|
  [Ticket, Owner].each(&:delete_all)
  answer = got.call
  bad << "#{name}: #{answer}" unless answer == want
end
check.call("created, new", "[true, true, true, false, 0]") { Ticket.created(Owner.new(name: "N")) }
check.call("created, saved", "[true, true, false, true, 1]") { Ticket.created(Owner.create!(name: "S")) }
check.call("created, nil", "[true, true, true, nil, 0]") { Ticket.created(nil) }
check.call("built, new", "[true, true, true, false, 0]n") { Ticket.built(Owner.new(name: "N")) }
check.call("built, saved", "[true, true, false, true, 1]n") { Ticket.built(Owner.create!(name: "S")) }
check.call("own, new", "[true, true, false]") { Ticket.given(Owner.new(name: "N")) }
check.call("own, saved", "[true, false, true]") { Ticket.given(Owner.create!(name: "S")) }
check.call("an id", "7") { Ticket.of(7) }
check.call("one id of a list", "7") { Ticket.of([7]) }
check.call("a list", "nil") { Ticket.of([7, 8]) }
check.call("a relation", "nil") { Ticket.of(Owner.all) }
check.call("names", "nil") { Ticket.named(["a", "b"]) }
check.call("a text for false", "[false, false, false]") { Ticket.opened("off") }
check.call("a text for true", "[true, true, true]") { Ticket.opened("1") }
check.call("an empty text", "[nil, nil]") { Ticket.watched("") }
check.call("polymorphic, new", %q(["Owner", true, false])) { Ticket.about(Owner.new(name: "N")) }
check.call("polymorphic, saved", %q(["Owner", true, true])) { Ticket.about(Owner.create!(name: "S")) }
check.call("another key", %q(["c", true])) { Coded.created(Owner.create!(code: "c")) }
check.call("found, new", "[true, true]") { Ticket.found(Owner.new(name: "N")) }
raise bad.join("\n") unless bad.empty?
puts "where keys passed""##;

#[test]
fn a_where_on_a_belongs_to_gives_a_new_record_the_key_alone() {
    let run = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/owner.rb", "class Owner < ApplicationRecord\nend\n")
        .write("app/models/owned.rb", "class Owned < ApplicationRecord\n  self.abstract_class = true\n  belongs_to :owner, optional: true\nend\n")
        .write("app/models/ticket.rb", TICKET)
        .write("app/models/coded.rb", CODED)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("where keys passed"), "{}", run.stdout);
}
