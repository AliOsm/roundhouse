//! `where(<polymorphic belongs_to>: value)` whose records only the run knows: a list, a relation, a called value, nil. Each
//! matches the rows of its records' types alone (`PolymorphicArrayValue`). `EXPECTED` is what ActiveRecord 8.1.4 prints.

use super::emit_and_run;

pub const SCRIPT: &str = "Probe.run\nputs \"probe passed\"\n";

pub const EXPECTED: &str = r##"list d,t
var d,d2
empty 
compact d
with_nil d,n
relation d
assoc d
all t,v
called d
called_nil n
scope d d2,t d,d2 n
through d
two d,t
not d2,v
not_rel t,v
find_by d2
finders d t nil
kinds au au nil 1
exists true false
count 2
built Vehicle true
destroyed d2,n,t,v
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write(
            "app/models/application_record.rb",
            r##"class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end
"##,
        )
        .write(
            "app/models/vehicle.rb",
            r##"class Vehicle < ApplicationRecord
  has_many :inspections, as: :subject
end
"##,
        )
        .write(
            "app/models/truck.rb",
            r##"class Truck < Vehicle
end
"##,
        )
        .write(
            "app/models/depot.rb",
            r##"class Depot < ApplicationRecord
  has_many :inspections, as: :subject
end
"##,
        )
        .write(
            "app/models/inspection.rb",
            r##"class Inspection < ApplicationRecord
  belongs_to :subject, polymorphic: true, optional: true
  belongs_to :yard, optional: true
  scope :about, ->(thing) { where(subject: thing) }
end
"##,
        )
        .write(
            "app/models/audit.rb",
            r##"class Audit < Inspection
end
"##,
        )
        .write(
            "app/models/yard.rb",
            r##"class Yard < ApplicationRecord
  has_many :inspections
  has_many :depots
end
"##,
        )
        .write(
            "app/models/probe.rb",
            r##"class Holder
  def initialize(thing)
    @thing = thing
  end

  attr_reader :thing
end

class Probe
  def self.names(rel)
    rel.order(:result).pluck(:result).join(",")
  end

  def self.run
    y = Yard.create!(name: "Y")
    t = Truck.create!(plate: "T1")
    v = Vehicle.create!(plate: "V1")
    d = Depot.create!(name: "D1", yard_id: y.id)
    d2 = Depot.create!(name: "D2")
    Inspection.create!(result: "t", subject: t, yard_id: y.id)
    Inspection.create!(result: "v", subject: v)
    Inspection.create!(result: "d", subject: d, yard_id: y.id)
    Inspection.create!(result: "d2", subject: d2)
    Inspection.create!(result: "n")
    puts "list #{names(Inspection.where(subject: [t, d]))}"
    list = [d, d2]
    puts "var #{names(Inspection.where(subject: list))}"
    puts "empty #{names(Inspection.where(subject: []))}"
    puts "compact #{names(Inspection.where(subject: [d, nil].compact))}"
    puts "with_nil #{names(Inspection.where(subject: [d, nil]))}"
    puts "relation #{names(Inspection.where(subject: Depot.where(name: "D1")))}"
    puts "assoc #{names(Inspection.where(subject: y.depots))}"
    puts "all #{names(Inspection.where(subject: Vehicle.all))}"
    puts "called #{names(Inspection.where(subject: Holder.new(d).thing))}"
    puts "called_nil #{names(Inspection.where(subject: Holder.new(nil).thing))}"
    puts "scope #{names(Inspection.about(d))} #{names(Inspection.about([t, d2]))} #{names(Inspection.about(Depot.all))} #{names(Inspection.about(nil))}"
    puts "through #{names(y.inspections.where(subject: y.depots))}"
    puts "two #{names(Inspection.where(subject: [t, d], yard: y))}"
    puts "not #{names(Inspection.where.not(subject: [t, d]))}"
    puts "not_rel #{names(Inspection.where.not(subject: Depot.all))}"
    puts "find_by #{Inspection.find_by(subject: Holder.new(d2).thing)&.result}"
    puts "finders #{Inspection.find_by(subject: d)&.result} #{Inspection.find_by!(subject: t).result} #{Inspection.find_by(subject: d, result: "t").inspect}"
    puts "kinds #{Audit.create!(result: "au", subject: d).result} #{Audit.find_by(subject: d)&.result} #{Audit.find_by(subject: t).inspect} #{Audit.where(subject: [d, t]).count}"
    Audit.delete_all
    puts "exists #{Inspection.exists?(subject: [d2])} #{Inspection.exists?(subject: [])}"
    puts "count #{Inspection.where(subject: [d, d2]).count}"
    built = Inspection.where(subject: Holder.new(t).thing).new
    puts "built #{built.subject_type} #{built.subject_id == t.id}"
    y.inspections.where(subject: y.depots.where(name: "D1")).destroy_all
    puts "destroyed #{names(Inspection.all)}"
  end
end
"##,
        )
        .write(
            "db/schema.rb",
            r##"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "vehicles", force: :cascade do |t|
    t.string "type"
    t.string "plate"
  end
  create_table "depots", force: :cascade do |t|
    t.string "name"
    t.integer "yard_id"
  end
  create_table "yards", force: :cascade do |t|
    t.string "name"
  end
  create_table "inspections", force: :cascade do |t|
    t.string "type"
    t.string "result"
    t.string "subject_type"
    t.integer "subject_id"
    t.integer "yard_id"
  end
end
"##,
        )
}
