use super::destroyed_record_save_app::{app, SCRIPT};

#[test]
fn a_destroyed_record_is_neither_new_nor_saved_again() {
    app().run_ruby(SCRIPT).assert_passes();
}

/// On Elixir a record is a value: `save!(validate: false)` hands its caller the one it saved, with its key.
#[test]
fn a_record_saved_without_validation_is_the_callers_on_elixir() {
    let planted = r##"class Sheet < ApplicationRecord
  def self.plant(label)
    sheet = Sheet.new(label: label)
    sheet.save!(validate: false)
    sheet.id
  end

  def replant
    save!(validate: false)
    id
  end
end
"##;
    let (emitted, errors) = app().write("app/models/sheet.rb", planted).emit(roundhouse::project::BuildTarget::Elixir);
    assert!(errors.is_empty(), "{errors:?}");
    let sheet = std::fs::read_to_string(emitted.join("lib/sheet.ex")).expect("the emitted model");
    assert!(sheet.contains("    {sheet, _} = sheet.__struct__.save_after_validation(sheet)\n    sheet.id\n"), "{sheet}");
    assert!(sheet.contains("    {record, _} = save_after_validation(record)\n    record.id\n"), "{sheet}");
}
