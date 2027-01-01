//! `support/has_many_waiting_records_app.rs` on the Ruby target, whose proxy also builds several records at once.

use super::has_many_waiting_records_app::{BLOCKS, COUNTED, FOUND, JOINED, KEYED, PENDING, WAITING, app, passes};

/// A list kept in a name shows what its owner holds of it at that moment: the owner may have saved it, let go of it, or been given another.
#[test]
fn a_list_kept_in_a_name_shows_what_its_owner_holds_now() {
    passes(app().run_ruby(WAITING));
}

/// A finder that asks by a condition reads the rows alone.
#[test]
fn a_finder_with_a_condition_passes_over_a_waiting_record() {
    passes(app().run_ruby(FOUND));
}

/// `has_many :note_tags, primary_key: :id` is the list it is with nothing said.
#[test]
fn a_join_that_says_its_primary_key_is_id_is_written_as_one_that_does_not() {
    passes(app().run_ruby(JOINED));
}

/// A second `belongs_to` on the key, with no counter, takes nothing from the one that has it.
#[test]
fn a_counter_is_kept_beside_another_belongs_to_on_its_key() {
    passes(app().run_ruby(COUNTED));
}

/// A list with a `primary_key:` gives that key to what is started on a part of it, not the owner's id.
#[test]
fn a_record_started_on_a_part_of_a_list_has_the_list_s_own_key() {
    passes(app().run_ruby(KEYED));
}

/// `build { |record| … }` adds the record after its block, once.
#[test]
fn a_record_built_with_a_block_is_added_once() {
    passes(app().run_ruby(BLOCKS));
}

/// After a rollback the rows are written with the next save; the callback of one takes its record off, and the others are still written.
#[test]
fn every_pending_row_is_written_when_a_callback_takes_a_record_off() {
    passes(app().run_ruby(PENDING));
}

/// The Ruby target's proxy: several records at once, and a list whose scope is SQL.
const MANY: &str = r##"Probe.clean
got = Shelf.told_exists
raise "exists? of a list whose scope is SQL: #{got.inspect}" unless got == [1, false, true]
Probe.clean
got = Post.many_built_new
raise "several on a new owner's joined list: #{got.inspect}" unless got == [["a", "b"], 2]
Probe.clean
got = Post.many_built_saved
raise "several on a saved owner's joined list: #{got.inspect}" unless got == [2, ["a", "b"], 2]
Probe.clean
got = Shelf.scoped_build_many_saved
raise "several on a scoped list, saved: #{got.inspect}" unless got == [["a", "red", true], ["b", "red", true]]
Probe.clean
got = Shelf.scoped_build_variable
raise "several from a variable: #{got.inspect}" unless got == [["a", "red", true], ["b", "red", true]]
Probe.clean
got = Shelf.told_block_new
raise "a block, on a list whose scope is SQL: #{got.inspect}" unless got == [1, [["x", true]]]
puts "probe passed"
"##;

/// The Ruby target's again: on Spinel a list of the target's own rows that has a scope shows its rows alone, as it did.
const SCOPED_AND_KEYED: &str = r##"Probe.clean
got = Shelf.keyed_scoped_new
raise "a scoped one's, of a new owner: #{got.inspect}" unless got == [["a", "a"], 2, true, 0]
puts "probe passed"
"##;

/// A new owner whose `primary_key:` column is set reads its list from the table, and what it was given comes after the rows.
#[test]
fn a_new_owner_s_scoped_list_shows_what_it_was_given() {
    passes(app().run_ruby(SCOPED_AND_KEYED));
}

/// `build([{ … }, { … }])` on a scoped list and on one `through:` a join.
#[test]
fn several_records_are_built_at_once() {
    passes(app().run_ruby(MANY));
}
