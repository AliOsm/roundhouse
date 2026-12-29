//! A String attribute changed in place (`record.title.strip!`, `record.body << "more"`). Each expected value is
//! ActiveRecord 8.1.4.1's.

use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "app/models/note.rb",
            r#"class Note < ApplicationRecord
  self.table_name = "articles"
  before_save :tidy

  def tidy
    title.strip!
    title.downcase!
  end

  def add(more)
    self.body << more
  end
end
"#,
        )
        .write("app/models/memo.rb", "class Memo < Note\nend\n")
        .write(
            "app/models/desk.rb",
            r##"class Desk
  def self.note(title)
    Note.find(Note.create!(title: title, body: "A long enough body").id)
  end

  def self.in_a_callback
    note = note(" One ")
    note.update!(body: "Another long body")
    Note.find(note.id).title
  end

  def self.saved
    note = note("two")
    note.title << "!"
    note.add(" more")
    changed = note.changed?
    note.save!
    found = Note.find(note.id)
    "#{changed} #{found.title} #{found.body}"
  end

  def self.just_created
    note = Note.create!(title: "three", body: "A long enough body")
    note.title << "!"
    changed = note.changed?
    note.save!
    "#{changed} #{Note.find(note.id).title}"
  end

  def self.twice
    note = note("six")
    first = note.title << "!"
    note.title << "?"
    note.save!
    "#{first} #{Note.find(note.id).title}"
  end

  def self.apart
    note = note("four")
    other = Note.find(note.id)
    note.title << "!"
    "#{note.title} #{other.title} #{note.title_was}"
  end

  def self.safely
    note = note("five")
    note.title&.upcase!
    memo = Memo.find(note.id)
    memo.title[0] = "F"
    "#{note.title} #{memo.title}"
  end
end
"##,
        )
}

const SCRIPT: &str = r##"
def check(name, got, want)
  raise "#{name}: #{got.inspect}, Rails #{want.inspect}" unless got == want
end

check "in a callback", Desk.in_a_callback, "one"
check "saved", Desk.saved, "true two! A long enough body more"
check "just created", Desk.just_created, "true three!"
check "twice", Desk.twice, "six!? six!?"
check "apart", Desk.apart, "four! four four"
check "safely", Desk.safely, "FIVE Five"
puts "mutable attributes passed"
"##;

#[test]
fn a_string_attribute_is_changed_in_place() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("mutable attributes passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_string_attribute_is_changed_in_place_natively() {
    let database = "Db.configure(\":memory:\")\nSchema.statements.each { |sql| Db.exec(sql) }\nActiveRecord.adapter = SqliteAdapter\n";
    let run = app().run_spinel(&format!("{database}{SCRIPT}"));
    run.assert_passes();
    assert!(run.stdout.contains("mutable attributes passed"), "{}", run.stdout);
}
