//! What `touch` leaves in `saved_changes`, in `after_touch` and after it. Expected values: Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write(
            "db/schema.rb",
            "ActiveRecord::Schema.define(version: 1) do\n  create_table \"shops\" do |t|\n    t.string \"name\"\n    t.datetime \"visited_at\"\n    t.datetime \"updated_at\"\n  end\nend\n",
        )
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write(
            "app/models/shop.rb",
            r#"class Shop < ApplicationRecord
  after_touch { SEEN << [saved_changes.keys.sort, previous_changes.keys.sort, saved_change_to_visited_at?, changes_to_save.keys] }
  SEEN = []

  def self.touched
    shop = create!(name: "a")
    shop.touch(:visited_at)
    was, now = shop.saved_changes["visited_at"]
    after = [was.nil?, now.nil?, shop.saved_changes.keys.sort, shop.saved_change_to_name?, shop.changed?, shop.previously_new_record?]
    shop.update!(name: "b")
    shop.touch
    SEEN + [after, shop.saved_changes.keys]
  end
end
"#,
        )
}

pub const SCRIPT: &str = r#"got = Shop.touched
want = [
  [["updated_at", "visited_at"], ["updated_at", "visited_at"], true, []],
  [["updated_at"], ["updated_at"], false, []],
  [true, false, ["updated_at", "visited_at"], false, false, false],
  ["updated_at"]
]
raise got.inspect unless got == want
puts "touch passed"
"#;
