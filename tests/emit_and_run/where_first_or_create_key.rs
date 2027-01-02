//! `where(owner: record).first_or_create` and `.first_or_initialize` give the new record the association's key and nothing
//! else. `find_or_create_by(owner: record)` gives it the record. Each answer is ActiveRecord 8.1.4's.

use super::emit_and_run;

#[path = "../support/prerequisite.rs"]
mod prerequisite;

const SCHEMA: &str = "ActiveRecord::Schema[8.1].define(version: 1) do
  create_table :owners do |t|
    t.string :name
    t.string :code
  end
  create_table :tickets do |t|
    t.string :name
    t.string :mark, null: false, default: \"m\"
    t.string :seal
    t.references :shelf, null: false, default: 3
    t.integer :owner_id
    t.integer :giver_id
    t.string :owner_code
    t.integer :rank, null: false, default: 4
    t.integer :hits, default: 5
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
  attribute :seal, :string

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

  # Conditions written out, which the compiler makes a statement of elsewhere.
  def self.literal
    made = Ticket.where(name: \"lit\", giver_id: 3).first_or_create
    again = Ticket.where(name: \"lit\").first_or_initialize
    bare = where(name: \"bare\").first_or_create
    missing = Ticket.where(giver_id: nil, name: \"none\").first_or_initialize
    [made.giver_id, again.id == made.id, bare.name, Ticket.where(name: \"chained\").first_or_create.name, missing.giver_id].inspect
  end

  def twin
    other = Ticket.where(name: \"twin\").first_or_create
    other.name.inspect
  end

  def self.ranked(rank)
    ticket = Ticket.where(rank: rank).first_or_initialize
    [ticket.rank, Ticket.new(rank: rank).rank].inspect
  end

  def self.counted(hits)
    ticket = Ticket.where(hits: hits).first_or_initialize
    [ticket.hits, Ticket.new(hits: hits).hits].inspect
  end

  def self.marked(mark)
    ticket = Ticket.where(mark: mark).first_or_initialize
    [ticket.mark, Ticket.new(mark: mark).mark, Ticket.new.mark].inspect
  end

  def self.sealed(seal)
    ticket = Ticket.where(seal: seal).first_or_initialize
    [ticket.seal, Ticket.new(seal: seal).seal].inspect
  end

  def self.shelved(shelf)
    ticket = Ticket.where(shelf_id: shelf).first_or_initialize
    [ticket.shelf_id, Ticket.new(shelf_id: shelf).shelf_id].inspect
  end

  # The variable stays a relation, whatever else is asked of it.
  def self.sorted(make)
    [1, 3, 2].each { |id| Ticket.create!(giver_id: id) }
    list = Ticket.where(giver_id: 1..3)
    sorted = list.sort { |a, b| b.giver_id <=> a.giver_id }
    list.first_or_create if make
    [sorted.map { |ticket| ticket.giver_id }, list.sort.length, list.sort(&:<=>).length, [3, 1, 2].sort(&:<=>)].inspect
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

// Its callback reads the name.
const STAMPED: &str = "class Stamped < ApplicationRecord
  self.table_name = \"tickets\"
  after_initialize { self.owner_code = name.to_s.upcase }

  def self.literal
    made = Stamped.where(name: \"s\").first_or_create
    made.owner_code.inspect
  end
end
";

const SCRIPT: &str = r##"bad = []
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
check.call("written out", %q([3, true, "bare", "chained", nil])) { Ticket.literal }
check.call("written out, in a record's method", %q("twin")) { Ticket.new.twin }
check.call("written out, with a callback", %q("S")) { Stamped.literal }
check.call("names", "nil") { Ticket.named(["a", "b"]) }
check.call("nil for a number", "[nil, nil]") { Ticket.ranked(nil) }
check.call("a text for a number", "[2, 2]") { Ticket.ranked("2") }
check.call("an empty text for a number", "[nil, nil]") { Ticket.counted("") }
check.call("nil for a text", %q([nil, nil, "m"])) { Ticket.marked(nil) }
check.call("a number for a text", %q(["5", "5", "m"])) { Ticket.marked(5) }
check.call("false for a text", %q(["f", "f", "m"])) { Ticket.marked(false) }
check.call("a declared text", %q(["t", "t"])) { Ticket.sealed(true) }
check.call("nil for a declared text", "[nil, nil]") { Ticket.sealed(nil) }
check.call("nil for a reference", "[nil, nil]") { Ticket.shelved(nil) }
check.call("a reference", "[8, 8]") { Ticket.shelved(8) }
check.call("a text for a reference", "[8, 8]") { Ticket.shelved("8") }
check.call("false for a reference", "[0, 0]") { Ticket.shelved(false) }
check.call("sorted", "[[3, 2, 1], 3, 3, [1, 2, 3]]") { Ticket.sorted(false) }
check.call("a text for false", "[false, false, false]") { Ticket.opened("off") }
check.call("a text for true", "[true, true, true]") { Ticket.opened("1") }
check.call("an empty text", "[nil, nil]") { Ticket.watched("") }
check.call("polymorphic, new", %q(["Owner", true, false])) { Ticket.about(Owner.new(name: "N")) }
check.call("polymorphic, saved", %q(["Owner", true, true])) { Ticket.about(Owner.create!(name: "S")) }
check.call("another key", %q(["c", true])) { Coded.created(Owner.create!(code: "c")) }
check.call("found, new", "[true, true]") { Ticket.found(Owner.new(name: "N")) }
raise bad.join("\n") unless bad.empty?
puts "where keys passed""##;

const BASE: &str = "class ApplicationRecord < ActiveRecord::Base
  primary_abstract_class
end
";
const OWNER: &str = "class Owner < ApplicationRecord
end
";
const OWNED: &str = "class Owned < ApplicationRecord
  self.abstract_class = true
  belongs_to :owner, optional: true
end
";

#[test]
fn a_where_on_a_belongs_to_gives_a_new_record_the_key_alone() {
    let run = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", BASE)
        .write("app/models/owner.rb", OWNER)
        .write("app/models/owned.rb", OWNED)
        .write("app/models/ticket.rb", TICKET)
        .write("app/models/coded.rb", CODED)
        .write("app/models/stamped.rb", STAMPED)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .run_ruby(&format!("Schema.statements.each {{ |sql| Db.exec(sql) }}\n{SCRIPT}"));
    run.assert_passes();
    assert!(run.stdout.contains("where keys passed"), "{}", run.stdout);
}

// Not the inherited association, which Spinel does not look up by.
#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_where_gives_a_new_record_the_key_alone_on_spinel() {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", BASE)
        .write("app/models/owner.rb", OWNER)
        .write("app/models/owned.rb", OWNED)
        .write("app/models/ticket.rb", TICKET)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .run_spinel_with_db(
            r##"got = Ticket.given(Owner.new(name: "N"))
raise "new #{got}" unless got == "[true, true, false]"
got = Ticket.about(Owner.new(name: "N"))
raise "polymorphic #{got}" unless got == %q(["Owner", true, false])
got = Ticket.literal
raise "written out #{got}" unless got == %q([3, true, "bare", "chained", nil])
got = Ticket.ranked(nil)
raise "nil #{got}" unless got == "[nil, nil]"
got = Ticket.ranked("2")
raise "text #{got}" unless got == "[2, 2]"
got = Ticket.counted("")
raise "empty #{got}" unless got == "[nil, nil]"
got = Ticket.marked(nil)
raise "nil text #{got}" unless got == %q([nil, nil, "m"])
got = Ticket.sealed(true)
raise "declared text #{got}" unless got == %q(["t", "t"])
got = Ticket.shelved(nil)
raise "reference #{got}" unless got == "[nil, nil]"
got = Ticket.marked(false)
raise "false text #{got}" unless got == %q(["f", "f", "m"])
Ticket.delete_all
got = Ticket.sorted(false)
raise "sorted #{got}" unless got == "[[3, 2, 1], 3, 3, [1, 2, 3]]"
got = Ticket.opened("off")
raise "off #{got}" unless got == "[false, false, false]"
"##,
        )
        .assert_passes();
}

#[test]
fn rails_gives_a_new_record_the_key_alone() {
    let helper = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/rails_oracle.rb");
    let script = format!(
        r#"require {helper:?}
unless RailsOracle.available?("activerecord", sqlite3: ">= 2.9")
  warn "where keys under Rails: #{{RailsOracle.label}} needs activerecord and sqlite3"
  exit 77
end
RailsOracle.activate("activerecord", sqlite3: ">= 2.9")
require "active_record"
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.verbose = false
{SCHEMA}{BASE}{OWNER}{OWNED}{TICKET}{CODED}{STAMPED}{SCRIPT}"#
    );
    let Some(out) = prerequisite::output_of(std::process::Command::new("ruby").args(["-e", &script])) else {
        return;
    };
    if out.status.code() == Some(77) {
        return prerequisite::missing(String::from_utf8_lossy(&out.stderr).trim());
    }
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}
