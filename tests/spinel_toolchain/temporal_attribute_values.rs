//! `temporal_attribute_values_app`'s times in the Spinel binary; its dates' pending pairs are CRuby's alone (`_cast_dirty_temporal`).

use super::temporal_attribute_values_app;

const TIMES: &str = r##"class Probe
  def self.kind(value)
    value.is_a?(Time) ? value.strftime("%F %T") : value.inspect
  end

  def self.run
    a = Author.create!(name: "ann", born_at: Time.utc(2020, 1, 2, 3, 4, 5))
    a = Author.find(a.id)
    puts kind(a[:born_at])
    puts kind(a.read_attribute(:born_at))
    puts kind(a.born_at_was)
    a.born_at = Time.utc(2021, 1, 1)
    puts kind(a.born_at_was)
    puts kind(a.changes["born_at"][0])
    a.save!
    puts kind(a.saved_changes["born_at"][0])
    puts kind(a.born_at_previously_was)
  end
end
"##;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_time_read_by_name_is_what_its_reader_answers() {
    let run = temporal_attribute_values_app::app().write("app/models/probe.rb", TIMES).run_spinel_with_db(temporal_attribute_values_app::SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains(&"2020-01-02 03:04:05\n".repeat(7)), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn it_is_in_the_zone_of_the_app() {
    let run = temporal_attribute_values_app::app().run_spinel_with_db(temporal_attribute_values_app::ZONE_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains(temporal_attribute_values_app::ZONE_EXPECTED), "{}", run.stdout);
}
