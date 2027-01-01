//! A record that was destroyed: it had its row, so it is not a new one, and no save gives it another. The expected values are
//! Active Record 8.1.4's.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/sheet.rb", r##"class Sheet < ApplicationRecord
  SEEN = []
  before_save :see

  def see
    SEEN << "saving"
  end
end
"##)
        .write("db/schema.rb", r##"ActiveRecord::Schema.define do
  create_table "sheets", force: :cascade do |t|
    t.string "label"
    t.integer "views"
  end
end
"##)
}

pub const SCRIPT: &str = r##"
Sheet::SEEN.clear
sheet = Sheet.create!(label: "t")
sheet.destroy
got = [sheet.new_record?, sheet.persisted?, sheet.destroyed?, Sheet::SEEN.length]
raise "a destroyed sheet: #{got.inspect}" unless got == [false, false, true, 1]
# Its callbacks run, and nothing is written.
got = [sheet.save, Sheet.count, sheet.destroyed?, Sheet::SEEN.length]
raise "saved again: #{got.inspect}" unless got == [false, 0, true, 2]
begin
  sheet.save!
  got = "saved"
rescue ActiveRecord::RecordNotSaved => e
  got = e.message
end
raise "with save!: #{got.inspect}" unless got == "Failed to save the record"
begin
  sheet.increment!(:views)
  got = "counted"
rescue ActiveRecord::ActiveRecordError => e
  got = e.message
end
raise "with increment!: #{got.inspect}" unless got == "cannot update a destroyed record"
got = [sheet, Sheet.new(label: "n")].map do |one|
  [:one_column, :two_columns].map do |write|
    begin
      write == :one_column ? one.update_column(:label, "z") : one.update_columns(label: "z", views: 2)
      "written"
    rescue ActiveRecord::ActiveRecordError => e
      e.message
    end
  end
end
raise "with update_column and update_columns: #{got.inspect}" unless got == [["cannot update a destroyed record"] * 2, ["cannot update a new record"] * 2]
puts "PASS"
"##;
