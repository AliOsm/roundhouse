//! What a has_many `through:` a join writes: the rows of the join, and the
//! records themselves only when they are new. The values are ActiveRecord
//! 8.1.4's, for the same models. The calls are in the app's own methods,
//! as in `has_many_list_writes.rs`; the lists the checks handle are the
//! Ruby target's proxy.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", r##"class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end
"##)
        .write("app/models/post.rb", r##"class Post < ApplicationRecord
  after_create :settle
  has_many :taggings
  has_many :tags, through: :taggings
  has_many :chosen_taggings, -> { where(kind: "chosen") }, class_name: "Tagging"
  has_many :chosen_tags, through: :chosen_taggings, source: :tag

  def settle
    update!(title: "settled") if title == "early"
    raise ArgumentError, "refused" if title == "refused"
  end

  def add(tag)
    tags << tag
    tag_names
  end

  def add_both(one, other)
    tags << [one, other]
    tag_names
  end

  def choose(tag)
    chosen_tags << tag
    chosen_tags.map(&:name)
  end

  def drop(tag)
    tags.delete(tag)
    tag_names
  end

  def drop_with_callbacks(tag)
    tags.destroy(tag)
    tag_names
  end

  def drop_all
    tags.delete_all
    tag_names
  end

  def drop_all_with_callbacks
    tags.destroy_all
    tag_names
  end

  def clear_tags
    tags.clear
    tag_names
  end

  def unchoose(tag)
    chosen_tags.delete(tag)
    chosen_tags.map(&:name)
  end

  def delete_the_long_ones
    tags.where(pages: 9).delete_all
  end

  def set(given)
    self.tags = given
    tag_names
  end

  def start(form, name)
    case form
    when "build" then tags.build(name: name)
    when "new" then tags.new(name: name)
    when "where" then tags.where(pages: 9).build(name: name)
    when "find" then tags.find_or_initialize_by(name: name)
    else tags.where(name: name).first_or_initialize
    end
  end

  def make(name)
    tags.create(name: name)
  end

  def make!(name)
    tags.create!(name: name)
  end

  def make_with_a_block(name)
    tags.create! { |tag| tag.name = name }
    tag_names
  end

  def reread
    tags.reload
    tag_names
  end

  def forget
    tags.reset
  end

  def any_row?
    tags.exists?
  end

  def tag_names
    tags.map(&:name)
  end

  # A post that has read its tags.
  def self.last_with_tags
    Post.includes(:tags).order(:id).to_a.last
  end

  def sorted_names
    tags.order(:name).map(&:name)
  end

  def tag_errors
    errors[:tags]
  end
end
"##)
        .write("app/models/tagging.rb", r##"class Tagging < ApplicationRecord
  belongs_to :post
  belongs_to :tag
  after_destroy :say_goodbye

  def say_goodbye
    Farewell.create!(label: "bye")
  end
end
"##)
        .write("app/models/tag.rb", r##"class Tag < ApplicationRecord
  has_many :taggings
  validates :name, presence: true

  def self.clear_named(name)
    where(name: name).clear
  end
end
"##)
        .write("app/models/crew.rb", r##"class Crew < ApplicationRecord
  has_many :taggings, foreign_key: :post_id
  has_many :tags, through: :taggings

  def add(tag)
    tags << tag
    tags.map(&:name)
  end
end
"##)
        .write("app/models/note.rb", r##"class Note < ApplicationRecord
  has_many :stickers, as: :subject
  has_many :tags, through: :stickers

  def add(tag)
    tags << tag
    tag_names
  end

  def drop(tag)
    tags.delete(tag)
    tag_names
  end

  def tag_names
    tags.map(&:name)
  end
end
"##)
        .write("app/models/memo.rb", r##"class Memo < Note
end
"##)
        .write("app/models/sticker.rb", r##"class Sticker < ApplicationRecord
  belongs_to :subject, polymorphic: true
  belongs_to :tag
end
"##)
        .write("app/models/paper.rb", r##"class Paper < ApplicationRecord
  self.abstract_class = true
  has_many :slips, foreign_key: :paper_id
  has_many :tags, through: :slips
  after_create :count_clips

  def add(tag)
    tags << tag
    tag_names
  end

  def drop(tag)
    tags.delete(tag)
    tag_names
  end

  def start(name)
    tags.build(name: name)
  end

  def tag_names
    tags.map(&:name)
  end

  def count_clips
    @clips_at_create = Clip.where(paper_id: id).count
  end

  def clips_at_create
    @clips_at_create
  end
end
"##)
        .write("app/models/sheet.rb", r##"class Sheet < Paper
  after_create :count_slips

  def count_slips
    @slips_at_create = Slip.where(paper_id: id).count
  end

  def slips_at_create
    @slips_at_create
  end
end
"##)
        .write("app/models/leaflet.rb", r##"class Leaflet < Paper
  has_many :clips, foreign_key: :paper_id
  has_many :tags, through: :clips
end
"##)
        .write("app/models/loose_leaf.rb", r##"class LooseLeaf < Paper
  has_many :tags, foreign_key: :paper_id
end
"##)
        .write("app/models/slip.rb", r##"class Slip < ApplicationRecord
  belongs_to :tag
end
"##)
        .write("app/models/clip.rb", r##"class Clip < ApplicationRecord
  belongs_to :tag
end
"##)
        .write("app/models/parcel.rb", r##"class Parcel < ApplicationRecord
  has_many :entries
  has_many :goods, through: :entries
  has_many :pins
  has_many :pinned_tags, through: :pins, source: :pinned, source_type: "Tag"
  has_many :remarks

  def remark(text)
    remarks.build(text: text)
  end

  def remark_texts
    remarks.map(&:text)
  end

  def add(good)
    goods << good
    codes
  end

  def drop(good)
    goods.delete(good)
    codes
  end

  def drop_twice(good)
    goods.delete(good, good)
    codes
  end

  def clear_goods
    goods.clear
    codes
  end

  def drop_with_callbacks(good)
    goods.destroy(good)
    codes
  end

  def set(given)
    self.goods = given
    codes
  end

  def codes
    goods.map(&:code)
  end

  def pin(tag)
    pinned_tags << tag
    pinned_tags.map(&:name)
  end

  def unpin(tag)
    pinned_tags.delete(tag)
    pinned_tags.map(&:name)
  end
end
"##)
        .write("app/models/depot.rb", r##"class Depot < ApplicationRecord
  has_many :entries, foreign_key: :parcel_id
  has_many :goods, through: :entries

  def drop(good)
    goods.delete(good)
    goods.map(&:code)
  end
end
"##)
        .write("app/models/crate.rb", r##"class Crate < ApplicationRecord
  has_many :slots
  has_many :goods, through: :slots, dependent: :destroy
  attr_accessor :twin

  def start(code)
    goods.build(code: code)
  end

  def add(good)
    goods << good
    codes
  end

  def drop_twice(good)
    goods.delete(good, good)
    codes
  end

  def set(given)
    self.goods = given
    codes
  end

  def codes
    goods.map(&:code)
  end

  # A crate that has read its rows.
  def self.last_with_slots
    Crate.includes(:slots).order(:id).to_a.last
  end

  # The crate's own list of the rows, beside the one of the goods.
  def slot_codes
    slots.map { |slot| slot.good.code }
  end
end
"##)
        .write("app/models/slot.rb", r##"class Slot < ApplicationRecord
  belongs_to :crate, counter_cache: true
  belongs_to :good, counter_cache: :uses
  before_create :save_crate_first
  after_create :use_crate

  def save_crate_first
    crate.save if crate.label == "saved first"
  end

  def use_crate
    case crate.label
    when "read again" then crate.reload
    when "saved again" then crate.save
    when "copied" then crate.twin = crate.dup
    end
  end
end
"##)
        .write("app/models/entry.rb", r##"class Entry < ApplicationRecord
  belongs_to :parcel, counter_cache: true, touch: true
  belongs_to :good, counter_cache: :uses
end
"##)
        .write("app/models/good.rb", r##"class Good < ApplicationRecord
end
"##)
        .write("app/models/pin.rb", r##"class Pin < ApplicationRecord
  belongs_to :parcel
  belongs_to :pinned, polymorphic: true
end
"##)
        .write("app/models/remark.rb", r##"class Remark < ApplicationRecord
  belongs_to :parcel
end
"##)
        .write("app/models/farewell.rb", r##"class Farewell < ApplicationRecord
end
"##)
        .write("app/models/probe.rb", r##"module Probe
  def self.clean
    [Tagging, Sticker, Slip, Clip, Slot, Crate, Entry, Pin, Remark, Tag, Good, Post, Crew, Note, Sheet, Leaflet, LooseLeaf, Parcel, Depot, Farewell].each(&:delete_all)
  end

  # The rows that join a post to its tags: which tag, and how chosen.
  def self.rows(post)
    Tagging.where(post_id: post.id).order(:id).map { |row| "#{Tag.find(row.tag_id).name}:#{row.kind}" }
  end

  def self.row_ids(post)
    Tagging.where(post_id: post.id).order(:id).map(&:id)
  end

  def self.tagged(*names)
    post = Post.create!(title: "t")
    names.each { |name| Tagging.create!(post_id: post.id, tag_id: Tag.create!(name: name).id, kind: "row") }
    post
  end

  def self.named(name)
    Tag.find_by!(name: name)
  end

  # The rows that join a parcel to its goods, the parcel's count of them, and the good's.
  def self.counted(parcel, good)
    [Entry.where(parcel_id: parcel.id, good_id: good.id).count, Parcel.find(parcel.id).entries_count, Good.find(good.id).uses]
  end
end
"##)
        .write("db/schema.rb", r##"ActiveRecord::Schema.define do
  create_table "posts", force: :cascade do |t|
    t.string "title"
  end
  create_table "crews", force: :cascade do |t|
    t.string "label"
  end
  create_table "notes", force: :cascade do |t|
    t.string "type"
  end
  create_table "sheets", force: :cascade do |t|
    t.string "label"
  end
  create_table "tags", force: :cascade do |t|
    t.string "name"
    t.integer "pages"
    t.integer "paper_id"
  end
  create_table "taggings", force: :cascade do |t|
    t.integer "post_id"
    t.integer "tag_id"
    t.string "kind"
  end
  create_table "stickers", force: :cascade do |t|
    t.string "subject_type"
    t.integer "subject_id"
    t.integer "tag_id"
  end
  create_table "slips", force: :cascade do |t|
    t.integer "paper_id"
    t.integer "tag_id"
  end
  create_table "leaflets", force: :cascade do |t|
    t.string "label"
  end
  create_table "loose_leafs", force: :cascade do |t|
    t.string "label"
  end
  create_table "clips", force: :cascade do |t|
    t.integer "paper_id"
    t.integer "tag_id"
  end
  create_table "farewells", force: :cascade do |t|
    t.string "label"
  end
  create_table "parcels", force: :cascade do |t|
    t.integer "entries_count", default: 0, null: false
    t.datetime "updated_at"
  end
  create_table "crates", force: :cascade do |t|
    t.string "label"
    t.integer "slots_count", default: 0, null: false
  end
  create_table "slots", force: :cascade do |t|
    t.integer "crate_id"
    t.integer "good_id"
  end
  create_table "depots", force: :cascade do |t|
    t.string "label"
  end
  create_table "remarks", force: :cascade do |t|
    t.integer "parcel_id"
    t.string "text"
  end
  create_table "entries", force: :cascade do |t|
    t.integer "parcel_id"
    t.integer "good_id"
  end
  create_table "goods", force: :cascade do |t|
    t.string "code"
    t.integer "uses", default: 0, null: false
  end
  create_table "pins", force: :cascade do |t|
    t.integer "parcel_id"
    t.string "pinned_type"
    t.integer "pinned_id"
  end
end
"##)
}

pub fn passes(run: emit_and_run::Run) {
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

pub const PUSHED: &str = r##"Probe.clean
post = Probe.tagged("a")
got = [post.add(Tag.create!(name: "b")), Probe.rows(post)]
raise "a saved tag: #{got.inspect}" unless got == [["a", "b"], ["a:row", "b:"]]
got = [post.add(Tag.new(name: "c")), Probe.rows(post), Tag.count]
raise "a new tag: #{got.inspect}" unless got == [["a", "b", "c"], ["a:row", "b:", "c:"], 3]
got = [post.add_both(Probe.named("b"), Tag.new(name: "d")), Probe.rows(post)]
raise "two at once, one of them there: #{got.inspect}" unless got == [["a", "b", "c", "b", "d"], ["a:row", "b:", "c:", "b:", "d:"]]
begin
  post.add_both(Tag.new(name: "e"), Tag.new(name: ""))
  raise "a tag that is not valid is added"
rescue ActiveRecord::RecordInvalid
  got = [Tag.count, Tagging.count]
end
raise "one of two not valid: #{got.inspect}" unless got == [4, 5]
got = [post.choose(Probe.named("a")), Probe.rows(post).last]
raise "through a scoped join: #{got.inspect}" unless got == [["a"], "a:chosen"]
Probe.clean
post = Post.new(title: "new")
got = [post.add(Tag.new(name: "a")), post.add(Tag.create!(name: "b")), Tag.count, Tagging.count]
raise "a new post's, before its save: #{got.inspect}" unless got == [["a"], ["a", "b"], 1, 0]
post.save!
got = [post.tag_names, Probe.rows(post), Tag.count]
raise "a new post's, after its save: #{got.inspect}" unless got == [["a", "b"], ["a:", "b:"], 2]
Probe.clean
notes = [Note.create!, Memo.create!]
got = notes.map { |note| note.add(Tag.create!(name: "a")) } + Sticker.order(:id).map { |row| [row.subject_type, notes.map(&:id).index(row.subject_id)] }
raise "a polymorphic join: #{got.inspect}" unless got == [["a"], ["a"], ["Note", 0], ["Note", 1]]
Probe.clean
sheet = Sheet.create!
got = [sheet.add(Tag.create!(name: "a")), Slip.where(paper_id: sheet.id).count]
raise "a list of an abstract parent: #{got.inspect}" unless got == [["a"], 1]
Probe.clean
crew = Crew.create!
tag = Tag.create!(name: "a")
begin
  crew.add(tag)
  raise "a row is saved for a post that is not there"
rescue ActiveRecord::RecordInvalid => e
  got = [e.message, Tagging.count.to_s]
end
raise "a row whose belongs_to is another class's: #{got.inspect}" unless got == ["Validation failed: Post must exist", "0"]
Post.create!(id: crew.id, title: "t")
got = [crew.add(tag), Tagging.where(post_id: crew.id, tag_id: tag.id).count]
raise "a row whose belongs_to finds one: #{got.inspect}" unless got == [["a"], 1]
puts "probe passed"
"##;

pub const TAKEN: &str = r##"Probe.clean
post = Probe.tagged("a", "b", "c")
other = Post.create!(title: "other")
other.add(Probe.named("a"))
got = [post.drop(Probe.named("a")), Probe.rows(post), Probe.rows(other), Tag.count, Farewell.count]
raise "delete: #{got.inspect}" unless got == [["b", "c"], ["b:row", "c:row"], ["a:"], 3, 0]
got = [post.drop_with_callbacks(Probe.named("b")), Probe.rows(post), Tag.count, Farewell.count]
raise "destroy: #{got.inspect}" unless got == [["c"], ["c:row"], 3, 1]
got = [post.drop_all, Probe.rows(post), Probe.rows(other), Tag.count, Farewell.count]
raise "delete_all: #{got.inspect}" unless got == [[], [], ["a:"], 3, 1]
post.add_both(Probe.named("a"), Probe.named("b"))
got = [post.drop_all_with_callbacks, Probe.rows(post), Probe.rows(other), Tag.count, Farewell.count]
raise "destroy_all: #{got.inspect}" unless got == [[], [], ["a:"], 3, 3]
post.add_both(Probe.named("a"), Probe.named("b"))
got = [post.clear_tags, Probe.rows(post), Probe.rows(other), Tag.count]
raise "clear: #{got.inspect}" unless got == [[], [], ["a:"], 3]
post.add(Probe.named("a"))
post.choose(Probe.named("a"))
got = [post.unchoose(Probe.named("a")), Probe.rows(post)]
raise "through a scoped join: #{got.inspect}" unless got == [[], ["a:"]]
Tag.create!(name: "long", pages: 9)
post.add(Probe.named("long"))
got = [post.delete_the_long_ones, Tag.count, Tag.where(name: "long").count, Tagging.where(post_id: post.id).count]
raise "part of the list: #{got.inspect}" unless got == [1, 3, 0, 2]
begin
  Tag.clear_named("a")
  got = ["cleared"]
rescue NoMethodError
  got = ["refused"]
end
got += [Tag.where(name: "a").count, Tag.count]
raise "clear on no one's list: #{got.inspect}" unless got == ["refused", 1, 3]
Probe.clean
note = Note.create!
memo = Memo.create!
[note, memo].each { |owner| owner.add(Tag.find_or_create_by!(name: "a")) }
got = [note.drop(Probe.named("a")), Sticker.count, memo.tag_names, Tag.count]
raise "a polymorphic join: #{got.inspect}" unless got == [[], 1, ["a"], 1]
Probe.clean
sheet = Sheet.create!
sheet.add(Tag.create!(name: "a"))
got = [sheet.drop(Probe.named("a")), Slip.count, Tag.count]
raise "a list of an abstract parent: #{got.inspect}" unless got == [[], 0, 1]
puts "probe passed"
"##;

pub const ASSIGNED: &str = r##"Probe.clean
post = Probe.tagged("a", "b")
kept = Probe.row_ids(post).last
got = [post.set([Probe.named("b"), Tag.new(name: "c")]), Probe.rows(post), Probe.row_ids(post).first == kept, Tag.count, Farewell.count]
raise "one kept, one new: #{got.inspect}" unless got == [["b", "c"], ["b:row", "c:"], true, 3, 0]
before = Probe.row_ids(post)
got = [post.set([Probe.named("c"), Probe.named("b")]).sort, Probe.row_ids(post) == before]
raise "the same ones: #{got.inspect}" unless got == [["b", "c"], true]
got = [post.set([Probe.named("c"), Probe.named("c")]), Probe.rows(post)]
raise "one of them twice: #{got.inspect}" unless got == [["c", "c"], ["c:", "c:"]]
post.add(Probe.named("b"))
got = [post.set([Probe.named("c"), Probe.named("b")]), Probe.rows(post)]
raise "one that was there twice: #{got.inspect}" unless got == [["b", "c"], ["b:", "c:"]]
got = [post.set([]), Probe.rows(post), Tag.count]
raise "none: #{got.inspect}" unless got == [[], [], 3]
begin
  post.set([Probe.named("a"), Tag.new(name: "")])
  raise "a tag that is not valid is assigned"
rescue ActiveRecord::RecordInvalid, ActiveRecord::RecordNotSaved
  got = [Probe.rows(post), Tag.count]
end
raise "one not valid: #{got.inspect}" unless got == [[], 3]
post = Post.new(title: "new")
got = [post.set([Probe.named("a"), Tag.new(name: "d")]), Tagging.count]
raise "a new post's, before its save: #{got.inspect}" unless got == [["a", "d"], 0]
post.save!
got = [post.tag_names, Probe.rows(post)]
raise "a new post's, after its save: #{got.inspect}" unless got == [["a", "d"], ["a:", "d:"]]
puts "probe passed"
"##;

pub const STARTED: &str = r##"FORMS = ["build", "new", "where", "find", "first"]
Probe.clean
got = FORMS.map do |form|
  post = Post.create!(title: form)
  tag = post.start(form, form)
  before = [tag.new_record?, post.tag_names, Tag.count]
  post.save!
  after = [tag.new_record?, post.tag_names, Probe.rows(post)]
  Probe.clean
  before + after
end
want = FORMS.map { |form| [true, [form], 0, false, [form], ["#{form}:"]] }
raise "a saved post's: #{got.inspect}" unless got == want
got = FORMS.map do |form|
  post = Post.new(title: form)
  tag = post.start(form, form)
  before = [tag.new_record?, post.tag_names, Tag.count]
  post.save!
  after = [tag.new_record?, post.tag_names, Probe.rows(post)]
  Probe.clean
  before + after
end
raise "a new post's: #{got.inspect}" unless got == want
post = Post.new(title: "t")
post.start("build", "a")
Post.transaction do
  post.save!
  raise ActiveRecord::Rollback
end
# Rails writes that row twice then: the one that was rolled back, and one for the tag, which is new again.
got = [Post.count, Tag.count, Tagging.count, post.save, Probe.rows(post), post.reread]
raise "saved again after a rollback: #{got.inspect}" unless got == [0, 0, 0, true, ["a:", "a:"], ["a", "a"]]
Probe.clean
post = Probe.tagged("a")
post.start("build", "b")
got = [post.tag_names, post.reread, post.save, Probe.rows(post)]
raise "read again: #{got.inspect}" unless got == [["a", "b"], ["a"], true, ["a:row"]]
Probe.clean
Probe.tagged("b")
post = Post.last_with_tags
post.start("build", "a")
got = [post.tag_names, post.sorted_names, post.save, post.sorted_names]
raise "in order, a list read before: #{got.inspect}" unless got == [["b", "a"], ["b"], true, ["a", "b"]]
Probe.clean
post = Post.create!(title: "t")
post.start("build", "a")
got = [post.tag_names, post.any_row?, post.save, post.any_row?]
raise "exists?: #{got.inspect}" unless got == [["a"], false, true, true]
Probe.clean
parcel = Parcel.create!
parcel.remark("r")
got = [parcel.add(Good.create!(code: "g")), parcel.save, parcel.remark_texts, Remark.count]
raise "a row that touches its owner: #{got.inspect}" unless got == [["g"], true, ["r"], 1]
Probe.clean
got = [Post.create!(title: "t"), Post.new(title: "t")].map do |post|
  post.start("build", "")
  [post.save, post.tag_errors, Tag.count]
end
raise "a tag that is not valid: #{got.inspect}" unless got == [[false, ["is invalid"], 0]] * 2
Probe.clean
post = Post.create!(title: "t")
got = [post.make("").new_record?, post.tag_names, post.save, post.tag_errors]
raise "one that create did not save: #{got.inspect}" unless got == [true, [""], false, ["is invalid"]]
post = Post.create!(title: "t")
begin
  post.make!("")
rescue ActiveRecord::RecordInvalid
  got = [post.tag_names, post.save]
end
raise "one that create! refused: #{got.inspect}" unless got == [[], true]
got = [post.make_with_a_block("x"), Probe.rows(post)]
raise "created with a block: #{got.inspect}" unless got == [["x"], ["x:"]]
Probe.clean
sheet = Sheet.new
sheet.start("a")
sheet.save!
got = [sheet.tag_names, Slip.where(paper_id: sheet.id).count, sheet.slips_at_create]
raise "a list of an abstract parent: #{got.inspect}" unless got == [["a"], 1, 1]
Probe.clean
leaflet = Leaflet.new
leaflet.start("a")
leaflet.save!
# Saved in the place of the last declaration, which is after the callbacks of the class above.
got = [leaflet.tag_names, Clip.where(paper_id: leaflet.id).count, Slip.count, leaflet.clips_at_create]
raise "the same list declared again: #{got.inspect}" unless got == [["a"], 1, 0, 0]
puts "probe passed"
"##;

pub const KEPT: &str = r##"Probe.clean
post = Post.new(title: "early")
post.set([Tag.create!(name: "a"), Tag.new(name: "b")])
post.save!
got = [post.title, Probe.rows(post), post.tag_names]
raise "a post saved again while it is created: #{got.inspect}" unless got == ["settled", ["a:", "b:"], ["a", "b"]]
post = Post.new(title: "new")
post.set([Probe.named("a"), Tag.new(name: "c")])
post.start("build", "d")
got = [post.reread, Tag.count]
post.save!
got += [Probe.rows(post), Tag.count]
raise "given, started, and the list read again: #{got.inspect}" unless got == [[], 2, ["a:", "c:"], 3]
post = Post.create!(title: "saved")
post.start("build", "d")
Post.transaction do
  post.save!
  post.reread
  raise ActiveRecord::Rollback
end
post.save!
got = [Probe.rows(post), Tag.count]
raise "started, saved, read again and rolled back: #{got.inspect}" unless got == [["d:"], 4]
post = Post.new(title: "new")
post.set([Probe.named("a")])
Post.transaction do
  post.save!
  post.reload
  raise ActiveRecord::Rollback
end
post.save!
got = Probe.rows(post)
raise "the post read again and rolled back: #{got.inspect}" unless got == []
post = Post.new(title: "early")
post.add(Tag.new(name: "e"))
post.forget
post.save!
got = [Probe.rows(post), post.reread]
raise "a list forgotten, and its post saved again while it is created: #{got.inspect}" unless got == [["e:"], ["e"]]
post = Post.create!(title: "saved")
2.times do |time|
  Post.transaction do
    post.set([Probe.named("b")])
    post.update!(title: "try #{time}")
    raise ActiveRecord::Rollback if time == 0
  end
end
got = [Probe.rows(post), post.reread]
raise "assigned again after a rollback: #{got.inspect}" unless got == [["b:"], ["b"]]
post = Post.new(title: "refused")
post.add(Probe.named("a"))
Post.transaction do
  begin
    post.save!
  rescue ArgumentError
    post.title = "taken"
  end
  post.save!
end
got = [Probe.rows(post), post.reread]
raise "saved again after its first save raised: #{got.inspect}" unless got == [["a:"], ["a"]]
post = Post.new(title: "t")
post.add(Probe.named("a"))
got = [post.drop(Probe.named("a")), post.save, Probe.rows(post)]
raise "taken off before the save: #{got.inspect}" unless got == [[], true, []]
post = Post.create!(title: "t")
begin
  post.set([Probe.named("a"), Tag.new(name: "")])
  raise "a tag that is not valid is assigned"
rescue ActiveRecord::RecordInvalid
  got = [post.drop_all_with_callbacks, post.save, Probe.rows(post)]
end
raise "refused, then all destroyed: #{got.inspect}" unless got == [[], true, []]
Probe.clean
got = [1, 2].map do |many|
  crate = Crate.new(label: "read again")
  many.times { |n| crate.add(Good.create!(code: "g#{n}")) }
  answer = [crate.save, Slot.count, crate.codes, crate.save, Slot.count]
  Probe.clean
  answer
end
raise "a row that reads its owner again: #{got.inspect}" unless got == [[true, 1, ["g0"], true, 1], [true, 2, ["g0", "g1"], true, 2]]
crate = Crate.new(label: "read again")
crate.start("n")
crate.add(Good.create!(code: "g"))
got = [crate.save, Slot.count, Good.count, crate.codes, crate.save, Slot.count]
raise "the same, with a record started before: #{got.inspect}" unless got == [true, 1, 1, ["g"], true, 1]
Probe.clean
crate = Crate.new(label: "saved again")
crate.start("n")
crate.add(Good.create!(code: "g"))
got = [crate.save, Slot.count, Good.count, crate.codes.sort, crate.save, Slot.count]
raise "a row that saves its owner: #{got.inspect}" unless got == [true, 3, 2, ["g", "n"], true, 3]
Probe.clean
crate = Crate.new
crate.add(Good.create!(code: "a"))
copy = crate.dup
got = [copy.save, copy.codes, Slot.count, crate.save, crate.codes, Slot.count]
raise "a copy: #{got.inspect}" unless got == [true, [], 0, true, ["a"], 1]
Probe.clean
crate = Crate.new(label: "copied")
crate.start("g")
crate.save!
copy = crate.twin
copy.label = "copy"
copy.start("h")
got = [copy.save, copy.codes, Slot.count, copy.reload.codes]
raise "a copy made while its original is saved: #{got.inspect}" unless got == [true, ["h"], 2, ["h"]]
Probe.clean
crate = Crate.create!(label: "x")
crate.add(Good.create!(code: "a"))
crate.update_columns(label: "saved first")
got = [crate.add(Good.create!(code: "b")), crate.add(Good.new(code: "c"))]
crate.start("d")
got += [crate.save, crate.codes, crate.set([Good.create!(code: "z"), Good.new(code: "y")])]
raise "a row that saves its owner before it is written: #{got.inspect}" unless got == [%w[a b], %w[a b c], true, %w[a b c d], %w[z y]]
Probe.clean
made = Crate.create!(label: "x")
%w[a b].each { |code| made.add(Good.create!(code: code)) }
crate = Crate.last_with_slots
got = [crate.slot_codes, crate.add(Good.create!(code: "c")), crate.slot_codes, crate.drop_twice(Good.find_by!(code: "a")), crate.slot_codes, crate.set([Good.create!(code: "z")]), crate.slot_codes]
raise "the rows read before: #{got.inspect}" unless got == [%w[a b], %w[a b c], %w[a b c], %w[b c], %w[b c], %w[z], %w[z]]
Probe.clean
post = Post.new(title: "t")
tag = Tag.create!(name: "a")
post.add(tag)
tag.name = "changed"
tag.destroy
got = [post.save, post.tag_names, Tagging.count, Tag.count]
raise "given, changed and destroyed: #{got.inspect}" unless got == [true, ["changed"], 1, 0]
Probe.clean
leaf = LooseLeaf.new(label: "x")
leaf.start("a")
got = [leaf.save, leaf.tag_names, Slip.count, Tag.where(paper_id: leaf.id).count]
raise "its own rows, where the class above has a join's: #{got.inspect}" unless got == [true, ["a"], 0, 1]
puts "probe passed"
"##;

pub const COUNTED: &str = r##"Probe.clean
Good.create!(code: "first")
good = Good.create!(code: "g")
parcel = Parcel.create!
got = [parcel.add(good), Probe.counted(parcel, good)]
raise "added: #{got.inspect}" unless got == [["g"], [1, 1, 1]]
# Read again: natively, a parcel does not count what is added to it until then.
parcel = Parcel.find(parcel.id)
got = [parcel.entries_count, parcel.drop(good), Probe.counted(parcel, good), parcel.entries_count]
raise "deleted: #{got.inspect}" unless got == [1, [], [0, 0, 0], 0]
parcel.add(good)
got = [parcel.clear_goods, Probe.counted(parcel, good)]
raise "cleared: #{got.inspect}" unless got == [[], [0, 0, 0]]
parcel.add(good)
got = [parcel.drop_with_callbacks(good), Probe.counted(parcel, good)]
raise "destroyed: #{got.inspect}" unless got == [[], [0, 0, 0]]
parcel.add(good)
got = [parcel.set([]), Probe.counted(parcel, good), Good.count]
raise "assigned none: #{got.inspect}" unless got == [[], [0, 0, 0], 2]
tag = Tag.create!(id: good.id, name: "a")
other = Pin.create!(parcel: parcel, pinned: good)
got = [parcel.pin(tag), Pin.where(parcel_id: parcel.id, pinned_type: "Tag", pinned_id: tag.id).count]
raise "a polymorphic source: #{got.inspect}" unless got == [["a"], 1]
got = [parcel.unpin(tag), Pin.order(:id).map(&:id) == [other.id], Tag.count]
raise "a polymorphic source's, deleted: #{got.inspect}" unless got == [[], true, 1]
parcel.add(good)
depot = Depot.create!(id: parcel.id)
got = [depot.drop(good), Probe.counted(parcel, good)]
raise "a row whose counter is another class's: #{got.inspect}" unless got == [[], [0, 1, 0]]
parcel.add(good)
got = [parcel.drop_twice(good), Good.find(good.id).uses]
raise "one given twice: #{got.inspect}" unless got == [[], 0]
other = Good.create!(code: "h")
crate = Crate.create!
got = [crate.set([good]), crate.slot_codes, crate.set([other]), crate.slot_codes, Crate.find(crate.id).slots_count, Good.order(:id).map(&:uses)]
raise "rows destroyed: #{got.inspect}" unless got == [["g"], ["g"], ["h"], ["h"], 1, [0, 0, 1]]
got = [crate.add(good), crate.slot_codes, crate.drop_twice(good), crate.slot_codes, Good.order(:id).map(&:uses)]
raise "rows destroyed, one given twice: #{got.inspect}" unless got == [["h", "g"], ["h", "g"], ["h"], ["h"], [0, 0, 1]]
Crate.create!
crate = Crate.last_with_slots
got = [crate.slot_codes, crate.set([good]), crate.slot_codes, crate.set([other]), crate.slot_codes, crate.drop_twice(other), crate.slot_codes]
raise "the crate's own rows, read before: #{got.inspect}" unless got == [[], ["g"], ["g"], ["h"], ["h"], [], []]
puts "probe passed"
"##;
