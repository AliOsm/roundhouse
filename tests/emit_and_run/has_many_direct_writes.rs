//! `support/has_many_direct_writes_app.rs` on the Ruby target, whose proxy also takes a list handed to a method.

use super::has_many_direct_writes_app::{
    BEGUN, CREATED, CREATED_ON_A_SCOPE, EVERY_WAY, KEYED, OLDER, OWNED, PUSHED, STARTED, TAKEN, UNKEYED, app, creating_app, older_app,
    passes, tabbed_app,
};

/// A list handed to a method: the Ruby target's proxy.
const PROXY_PUSHED: &str = r##"Probe.clean
def add_to(list, *records) = list.push(*records)
shelf = Shelf.create!(code: "s")
list = shelf.books
list.to_a
got = [add_to(list, Book.new(title: "a"), Book.new(title: "b")).equal?(list), list.map(&:title), Probe.books, shelf.books.size]
raise "a list handed to a method: #{got.inspect}" unless got == [true, %w[a b], %w[a* b*], 2]
got = [add_to(shelf.discs, Disc.new(title: "a"), Disc.new(title: "")), Disc.count]
raise "one of two not valid: #{got.inspect}" unless got == [nil, 0]
begin
  Library.create!(name: "l").books << Book.new(title: "")
  got = "answered"
rescue ActiveRecord::RecordInvalid => e
  got = e.message
end
raise "one through another list: #{got.inspect}" unless got == "Validation failed: Title can't be blank"
Probe.clean
shelf = Probe.shelf("a")
other = Shelf.create!(code: "o")
loose = Book.create!(title: "loose", shelf: other)
add_to(shelf.books, loose)
got = [loose.shelf.equal?(shelf), shelf.books_count, shelf.books.size, Probe.counted(shelf), other.books_count, Probe.counted(other)]
raise "another shelf's book: #{got.inspect}" unless got == [true, 2, 2, [2, 1], 1, [0, 0]]
list = Shelf.find(shelf.id).books
got = [list.append(Book.new(title: "b")).equal?(list), list.concat(Book.new(title: "c")).equal?(list), (list << Book.new(title: "d")).equal?(list), list.size]
raise "one list, under each name: #{got.inspect}" unless got == [true, true, true, 5]
puts "proxy passed"
"##;

/// `push`, `append` and `concat` are `<<` with several records; one that is not valid stays in the list, and none is written.
#[test]
fn records_added_under_each_name_are_saved_with_their_owners_key() {
    passes(app().run_ruby(&format!("{PUSHED}{PROXY_PUSHED}")));
}

/// Ids for records, `delete_all` told how, and a list handed to a method: the Ruby target's proxy.
const PROXY_TAKEN: &str = r##"Probe.clean
def take(list, *records) = list.delete(*records)
shelf = Probe.shelf("a", "b", "c")
a, b, c = Book.order(:id).to_a
list = shelf.books
list.to_a
got = [take(list, a).map(&:title), take(list, b.id).map(&:title), list.map(&:title), Probe.books, Probe.counted(shelf), shelf.books_count]
raise "books, one by its id: #{got.inspect}" unless got == [%w[a], %w[b], %w[c], %w[a b c*], [1, 3], 1]
got = [take(shelf.discs, Disc.first).map(&:title), Farewell.count, take(shelf.maps, Map.first).map(&:title), Probe.counted(shelf), Farewell.count]
raise "discs and maps: #{got.inspect}" unless got == [%w[a], 1, %w[a], [1, 2], 1]
got = [shelf.maps.delete_all(:nullify), Probe.maps, Probe.counted(shelf), shelf.labels.delete_all(:delete_all), Label.count]
raise "delete_all, told how: #{got.inspect}" unless got == [2, %w[b c], [1, 0], 3, 0]
begin
  shelf.books.delete_all(:destroy)
rescue ArgumentError => e
  got = e.message
end
raise "delete_all, told wrong: #{got.inspect}" unless got == "Valid values are :nullify or :delete_all"
list = shelf.books
got = [list.clear.equal?(list), list.size, Probe.books, shelf.books.destroy(*Book.order(:id).first(1)).map(&:title), Book.count]
raise "clear, and destroy: #{got.inspect}" unless got == [true, 0, %w[a b c], %w[a], 2]
Probe.clean
list = Probe.shelf("a", "b", "c").books
got = [take(list, Book.find_by!(title: "a")).map(&:title), list.loaded?, list.size, list.map(&:title), list.destroy(Book.find_by!(title: "b")).map(&:title), list.map(&:title)]
raise "a list not read yet: #{got.inspect}" unless got == [%w[a], false, 2, %w[b c], %w[b], %w[c]]
puts "proxy passed"
"##;

/// `delete`, `destroy`, `delete_all` and `clear`: a row destroyed, deleted, or left without its owner, and the owner's counter with it.
#[test]
fn records_taken_off_go_as_the_dependent_option_says() {
    passes(app().run_ruby(&format!("{TAKEN}{PROXY_TAKEN}")));
}

/// A list read by its first name is an Array natively, which has no `new`.
const PROXY_STARTED: &str = r##"Probe.clean
got = [Shelf.new(code: "u"), Shelf.create!(code: "v")].map do |owner|
  owner.make_with_a_block("w").title
rescue ActiveRecord::RecordNotSaved => e
  e.message
end
raise "created with a block: #{got.inspect}" unless got == ["You cannot call create unless the parent is saved", "w"]
Probe.clean
shelf = Probe.shelf("a", "b")
got = ["Array", "wrap", "either"].map do |form|
  apart = shelf.books_apart(form)
  apart.delete(Book.first)
  apart.push(Book.new(title: "c"))
  answer = [apart.map(&:title), Probe.books, shelf.titles]
  apart.clear
  answer + [Probe.books, shelf.books.to_ary.clear, shelf.titles]
end
raise "a list made an Array: #{got.inspect}" unless got == [[%w[b c], %w[a* b*], %w[a b], %w[a* b*], [], %w[a b]]] * 3
apart = Kernel.Array(shelf.books)
apart.delete(Book.first)
got = [apart.map(&:title), Probe.books]
raise "a list made an Array by Kernel: #{got.inspect}" unless got == [%w[b], %w[a* b*]]
puts "proxy passed"
"##;

/// `build`, `where(…).build`, `find_or_initialize_by` and `first_or_initialize`: listed, validated and saved with the shelf.
#[test]
fn a_record_started_from_the_list_or_a_part_of_it_is_saved_with_its_owner() {
    passes(app().run_ruby(&format!("{STARTED}{PROXY_STARTED}")));
}

/// `primary_key: :code`: the shelf's code, not its id, on every row the list writes.
#[test]
fn a_list_keyed_by_another_column_writes_that_column() {
    passes(app().run_ruby(KEYED));
}

/// Emptied, the list of a shelf with no code leaves alone the rows of nobody.
#[test]
fn a_list_of_an_owner_without_its_key_takes_no_row() {
    passes(tabbed_app().run_ruby(UNKEYED));
}

/// The same list asked by name from outside its model: the Ruby target's proxy.
const PROXY_BEGUN: &str = r##"Probe.clean
Label.create!(shelf_code: "s", title: "a")
Label.create!(shelf_code: "s", title: "b")
shelf = Shelf.new(code: "s")
shelf.stick("build", "d")
got = [shelf.labels.size, shelf.labels.first&.title, shelf.labels.last&.title, shelf.labels.empty?, shelf.labels.any?, shelf.labels.first(1).size, shelf.labels.length]
raise "a new shelf's labels, by its code: #{got.inspect}" unless got == [3, "a", "d", false, true, 1, 3]
got = [shelf.labels.destroy_all.size, Label.count, shelf.label_titles]
raise "destroyed: #{got.inspect}" unless got == [3, 0, []]
puts "proxy passed"
"##;

/// A record's own `save` saves its new owner first; an `as:` list, a scoped one and one with a `primary_key:` hold it as any
/// other does; one created on a part of a list read before is on that list; `find_or_create_by!` in a value's place.
#[test]
fn a_record_begun_on_a_list_knows_its_owner() {
    passes(app().run_ruby(&format!("{BEGUN}{PROXY_BEGUN}")));
}

/// The forms a model's own method cannot write yet.
const PROXY_OWNED: &str = r##"Probe.clean
other = Shelf.create!(code: "o")
shelf = Shelf.create!(code: "s")
got = [
  shelf.long_books.find_or_create_by!(title: "a", shelf_id: other.id),
  shelf.long_books.find_or_create_by(title: "b", shelf: other) { |book| book.pages = 3 },
  shelf.books.find_or_create_by!(title: "c", shelf_id: other.id),
  shelf.long_books.where(title: "w").first_or_create!(title: "d", shelf_id: other.id),
].map { |book| book.shelf_id == shelf.id }
raise "found or created: #{got.inspect}" unless got == [true] * 4
notice = shelf.red_notices.find_or_create_by!(title: "e", about: other)
got = [notice.about_id == shelf.id, notice.about_type, notice.color]
raise "a notice found or created: #{got.inspect}" unless got == [true, "Shelf", "red"]
puts "proxy passed"
"##;

/// A record is its list's owner's, whatever key, owner or type it is given, as Rails' `initialize_attributes` has it; and a list with
/// a scope or `inverse_of: false` leaves its new owner off the record.
#[test]
fn a_record_made_on_a_list_is_its_owners_whatever_key_it_is_given() {
    passes(app().run_ruby(&format!("{EVERY_WAY}{OWNED}{PROXY_OWNED}")));
}

/// The same where the app only creates on its lists, which hold nothing then.
#[test]
fn a_record_created_on_a_list_that_holds_none_is_its_owners() {
    passes(creating_app().run_ruby(CREATED));
    passes(creating_app().run_ruby(CREATED_ON_A_SCOPE));
}

/// `config.active_record.automatic_scope_inversing`, on since `load_defaults` 7.0.
#[test]
fn a_record_of_a_scoped_list_has_no_owner_to_save_before_rails_7_defaults() {
    passes(older_app().run_ruby(&format!("{EVERY_WAY}{OLDER}")));
}
