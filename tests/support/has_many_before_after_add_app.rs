//! A has_many's `before_add:` and `after_add:` run around each record its owner is given: built, created, pushed or
//! assigned. The expected lines are ActiveRecord 8.1.4's.

use super::emit_and_run;

pub const SCRIPT: &str = "Probe.run\nputs \"probe passed\"\n";

pub const EXPECTED: &str = r##"build: before "a" false true 0; after a false 1
new: before "n" false true 1; after n false 2
create!: before "b" false true 0; after b true 1
create: before "c" false true 1; after c true 2
create invalid: before "" false true 2; after  false 3
create! invalid: before "" false true 3 raised ActiveRecord::RecordInvalid
push: before "d" false false 2; after d true 3
push two: before "e" false false 3; after e true 4; before "f" false false 4; after f true 5
banned: before "banned" false true 5 raised ArgumentError
after banned 5 0
delete: 
destroy: 
replace: before "x" false false 0; after x true 1
clear: 
destroy_all: 
new owner build: before "q" false true 0; after q false 1
new owner push: before "r" false false 1; after r false 2
new owner save: 
limit: before "l0" false true 2; after l0 false 3; before "l1" false true 3; after l1 false 4; before "l2" false true 4; after l2 false 5
["Tracks too many", "Tracks too many"]
new owner assign: before "one" false false 0; after one false 1; before "two" false false 1; after two false 2
new owner assign again: before "three" false false 1; after three false 2
assigned save: 
["one", "three"]
["one", "three"]
new with: before "w" false false 0; after w false 1
loaded create: before "lc" false true 2; after lc true 3
["one", "three", "lc"]
loaded build: before "lb" false true 3; after lb false 4
found owner: 
4
load: 
owner destroy: 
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
            "app/models/playlist.rb",
            r##"class Playlist < ApplicationRecord
  has_many :tracks, dependent: :destroy,
    before_add: [:note_before, :limit], after_add: ->(owner, track) { owner.events << "after #{track.title} #{track.persisted?} #{owner.tracks.size}" }

  def events
    @events ||= []
  end

  def drain
    out = events.join("; ")
    events.clear
    out
  end

  def note_before(track)
    events << "before #{track.title.inspect} #{track.persisted?} #{track.playlist.equal?(self)} #{tracks.size}"
  end

  def limit(track)
    errors.add(:tracks, "too many") if tracks.size >= 3
    raise ArgumentError, "banned" if track.title == "banned"
  end
end
"##,
        )
        .write(
            "app/models/track.rb",
            r##"class Track < ApplicationRecord
  belongs_to :playlist, optional: true
  validates :title, presence: true
end
"##,
        )
        .write(
            "app/models/probe.rb",
            r##"class Probe
  def self.show(label, list)
    yield
    puts "#{label}: #{list.drain}"
  rescue StandardError => e
    puts "#{label}: #{list.drain} raised #{e.class}"
  end

  def self.run
    p = Playlist.create!(name: "late")
    show("build", p) { p.tracks.build(title: "a") }
    show("new", p) { p.tracks.new(title: "n") }
    p = Playlist.find(p.id)
    b = nil
    show("create!", p) { b = p.tracks.create!(title: "b") }
    show("create", p) { p.tracks.create(title: "c") }
    show("create invalid", p) { p.tracks.create(title: "") }
    show("create! invalid", p) { p.tracks.create!(title: "") }
    p = Playlist.find(p.id)
    show("push", p) { p.tracks << Track.new(title: "d") }
    show("push two", p) { p.tracks.push(Track.new(title: "e"), Track.new(title: "f")) }
    p = Playlist.find(p.id)
    show("banned", p) { p.tracks.build(title: "banned") }
    puts "after banned #{p.tracks.size} #{Track.where(title: "banned").count}"
    p = Playlist.find(p.id)
    show("delete", p) { p.tracks.delete(b) }
    show("destroy", p) { p.tracks.destroy(p.tracks.find_by(title: "c")) }
    show("replace", p) { p.tracks = [Track.new(title: "x")] }
    show("clear", p) { p.tracks.clear }
    p.tracks.create!(title: "y")
    p.drain
    show("destroy_all", p) { p.tracks.destroy_all }
    q = Playlist.new(name: "new")
    show("new owner build", q) { q.tracks.build(title: "q") }
    show("new owner push", q) { q.tracks << Track.new(title: "r") }
    show("new owner save", q) { q.save! }
    show("limit", q) { 3.times { |i| q.tracks.build(title: "l#{i}") } }
    puts q.errors.full_messages.inspect
    r = Playlist.new(name: "assigned")
    one = Track.new(title: "one")
    show("new owner assign", r) { r.tracks = [one, Track.new(title: "two")] }
    show("new owner assign again", r) { r.tracks = [one, Track.new(title: "three")] }
    show("assigned save", r) { r.save! }
    puts r.tracks.map(&:title).inspect, Track.where(playlist_id: r.id).order(:id).map(&:title).inspect
    show("new with", Playlist.new(name: "w", tracks: [Track.new(title: "w")])) { nil }
    r = Playlist.find(r.id)
    r.tracks.to_a
    show("loaded create", r) { r.tracks.create!(title: "lc") }
    puts r.tracks.map(&:title).inspect
    show("loaded build", r) { r.tracks.build(title: "lb") }
    show("found owner", r) { Playlist.find(r.id).tracks.create!(title: "fo") }
    puts Track.where(playlist_id: r.id).count
    show("load", q) { Playlist.find(q.id).tracks.to_a }
    show("owner destroy", q) { q.destroy }
  end
end
"##,
        )
        .write(
            "db/schema.rb",
            r##"ActiveRecord::Schema.define do
  create_table "playlists", force: :cascade do |t|
    t.string "name"
  end
  create_table "tracks", force: :cascade do |t|
    t.string "title"
    t.integer "playlist_id"
  end
end
"##,
        )
}
