//! A cast an app writes in its own method stays, on a column a numericality check reads raw.

use super::emit_and_run::real_blog;

#[test]
fn a_cast_the_app_writes_reaches_the_column() {
    let run = real_blog()
        .edit(
            "db/schema.rb",
            "  create_table \"articles\"",
            "  create_table \"marks\", force: :cascade do |t|\n    t.integer \"score\"\n  end\n\n  create_table \"articles\"",
        )
        .write(
            "app/models/mark.rb",
            "class Mark < ApplicationRecord\n  validates :score, numericality: true\n\n  def assign_from_text(text)\n    self.score = text.to_i\n  end\nend\n",
        )
        .run_ruby(r####"mark = Mark.new
mark.assign_from_text("abc")
raise [mark.score, mark.errors.full_messages].inspect unless mark.valid? && mark.score == 0
raise "a text" if Mark.new(score: "abc").valid?
puts "CAST_OK"
"####);
    run.assert_passes();
    assert!(run.stdout.contains("CAST_OK"), "{}", run.stdout);
}
