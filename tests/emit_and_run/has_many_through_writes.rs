//! `support/has_many_through_writes_app.rs` on the Ruby target, whose proxy also takes a list handed to a method.

use super::has_many_through_writes_app::{ASSIGNED, COUNTED, KEPT, PUSHED, STARTED, TAKEN, app, passes};

/// The other names of `<<`, a list handed to a method and rows inserted at once: the Ruby target's proxy.
const PROXY_PUSHED: &str = r##"Probe.clean
def add_to(list, *tags) = list.push(*tags)
post = Probe.tagged("a")
b, c, d, e = %w[b c d e].map { |name| Tag.create!(name: name) }
got = [add_to(post.tags, b, c).equal?(nil), post.tags.append(d).map(&:name), post.tags.concat([e]).map(&:name), Probe.rows(post)]
raise "push, append, concat: #{got.inspect}" unless got == [false, %w[a b c d], %w[a b c d e], %w[a:row b: c: d: e:]]
list = post.tags
list.to_a
list << Tag.create!(name: "f")
got = [list.map(&:name).last, list.size, Post.find(post.id).tags.size]
raise "a list kept in a name, read before: #{got.inspect}" unless got == ["f", 6, 6]
begin
  post.tags.insert_all([{ name: "g" }])
  got = [Tag.count, "inserted"]
rescue ArgumentError => e
  got = [Tag.count, e.message]
end
raise "rows inserted at once: #{got.inspect}" unless got == [6, "Bulk insert or upsert is currently not supported for has_many through association"]
"##;

/// `post.tags << tag` writes the row that joins them, and the tag when it is new; a new post's are written with it.
#[test]
fn a_record_pushed_onto_a_joined_list_is_saved_with_its_row() {
    passes(app().run_ruby(&format!("{PUSHED}{PROXY_PUSHED}")));
}

/// Ids for records, and a list handed to a method: the Ruby target's proxy.
const PROXY_TAKEN: &str = r##"Probe.clean
def take(list, *tags) = list.delete(*tags)
post = Probe.tagged("a", "b", "c", "d")
a, b, c, d = %w[a b c d].map { |name| Probe.named(name) }
got = [take(post.tags, a, b).map(&:name), post.tags.delete(c.id).map(&:name), post.tags.destroy(d.id).map(&:name), Tag.count, Tagging.count, Farewell.count]
raise "records and ids: #{got.inspect}" unless got == [%w[a b], %w[c], %w[d], 4, 0, 1]
post.tags << [a, b]
list = post.tags
list.to_a
list.delete(a)
got = [list.map(&:name), post.tags.clear.to_a, Tag.count]
raise "a list kept in a name, read before: #{got.inspect}" unless got == [%w[b], [], 4]
"##;

/// `delete`, `destroy`, `delete_all`, `destroy_all` and `clear` of the whole list; of part of it, the records go.
#[test]
fn a_record_taken_off_a_joined_list_stays_and_its_row_goes() {
    passes(app().run_ruby(&format!("{TAKEN}{PROXY_TAKEN}")));
}

/// `post.tags = […]` leaves alone the row of a tag it keeps, with what else the row says.
#[test]
fn assigning_a_joined_list_writes_what_changes() {
    passes(app().run_ruby(ASSIGNED));
}

/// `post.tags.build` and its like: listed, validated and saved with the post, and joined to it.
#[test]
fn a_record_started_on_a_joined_list_is_saved_with_its_owner() {
    passes(app().run_ruby(STARTED));
}

/// A method of the class above adds to a list declared again below as one of its own rows: the Ruby target's proxy.
const PROXY_KEPT: &str = r##"Probe.clean
leaf = LooseLeaf.new(label: "x")
leaf.start("a")
leaf.save!
got = [leaf.add(Tag.new(name: "b")), Slip.count, Tag.where(paper_id: leaf.id).count]
raise "given by a method of the class above: #{got.inspect}" unless got == [["a", "b"], 0, 2]
leaf = LooseLeaf.new(label: "y")
leaf.add(Tag.new(name: "c"))
leaf.add(Tag.create!(name: "d"))
got = [leaf.save, leaf.tag_names.sort, Slip.count, Tag.where(paper_id: leaf.id).count]
raise "the same, before it is saved: #{got.inspect}" unless got == [true, %w[c d], 0, 2]
"##;

/// What a new post was given has its row when the post is created, whatever is saved or read again before.
#[test]
fn a_new_owner_s_records_keep_their_rows() {
    passes(app().run_ruby(&format!("{KEPT}{PROXY_KEPT}")));
}

/// The parcel in hand counts what was added to it too: the Ruby target's rows count in memory.
const COUNTED_IN_HAND: &str = r##"Probe.clean
good = Good.create!(code: "g")
parcel = Parcel.create!
got = [parcel.add(good), parcel.entries_count, parcel.drop(good), parcel.entries_count]
raise "the parcel in hand: #{got.inspect}" unless got == [["g"], 1, [], 0]
other = Good.create!(code: "h")
crate = Crate.create!
got = [crate.set([good]), crate.slots_count, crate.set([other]), crate.slots_count]
raise "the crate in hand, its rows destroyed: #{got.inspect}" unless got == [["g"], 1, ["h"], 1]
"##;

/// Rows deleted without their callbacks still take the counters those keep, and only the rows of the list's own class go.
#[test]
fn the_counters_of_a_join_follow_its_rows() {
    passes(app().run_ruby(&format!("{COUNTED}{COUNTED_IN_HAND}")));
}
