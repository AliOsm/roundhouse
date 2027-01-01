//! `delegate_class_app` on Spinel, whose own `delegate` makes the class.

use super::delegate_class_app::app;

const SCRIPT: &str = r##"def check(got, expected) = got == expected || raise(got)
card = StampedCard.new(Card.new("ann", 2), ["a"])
check([card.title, card.title("?"), card.name, card.size].inspect, '["ANN!", "ANN?", "ann", 2]')
check([card.row, card.told, card.full?].inspect, '[["ann", 2], "ann: 2", false]')
card.size = 1
check([card.full?, card.card.size].inspect, '[true, 1]')
card.__setobj__(Card.new("bob", 5))
check(card.title, 'BOB!')
books = [Book.create!(title: "Dune", pages: 400), Book.create!(title: "Emma", pages: 200)]
list = BookList.of(books, "t1")
check([list.size, list.titles, list.next?].inspect, '[2, ["Dune", "Emma"], true]')
check(list.select { |b| b.thick? }.map { |b| b.title }.inspect, '["Dune"]')
list << Book.new(title: "Ubik", pages: 210)
check([list.last.title, BookList.new.next?, list.length].inspect, '["Ubik", false, 3]')
queue = Desk::Queue::Open.new(Desk::Queue.new(["Ann"]))
check(queue.add("bob").add("cy").names.inspect, '["Ann", "Bob", "Cy"]')
label = BookLabel.new(books[0])
check([label.title, label.told, label.thick?].inspect, '["<Dune>", "<Dune> 400", true]')
"##;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_class_made_by_delegate_class_sends_on_what_it_does_not_define_on_spinel() {
    app().run_spinel_with_db(SCRIPT).assert_passes();
}
