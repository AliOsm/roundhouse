//! A rescued error asked `respond_to?` in the forms a branch is guarded with, over an error that answers and one that
//! does not.

use super::emit_and_run::{Overlay, real_blog};

pub fn app() -> Overlay {
    real_blog()
        .write(
            "app/models/desk_busy.rb",
            "class DeskBusy < StandardError\n  def response = \"busy until noon\"\nend\n",
        )
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            MODEL,
        )
}

const MODEL: &str = r##"class Article < ApplicationRecord
  def self.seat(busy)
    raise DeskBusy, "desk" if busy
    raise ArgumentError, "plain"
  end

  def self.joined(busy)
    seat(busy)
  rescue StandardError => e
    e.respond_to?(:response) && e.response.present? ? "joined #{e.response}" : "none"
  end

  def self.after_unless(busy)
    seat(busy)
  rescue StandardError => e
    unless e.respond_to?(:response) && e.response.present?
      return e.message
    end
    "after #{e.response}"
  end

  def self.after_if(busy)
    seat(busy)
  rescue StandardError => e
    return e.message if !e.respond_to?(:response) || e.response.blank?
    "past #{e.response}"
  end

  def self.otherwise(busy)
    seat(busy)
  rescue StandardError => e
    if !e.respond_to?(:response)
      e.message
    else
      "else #{e.response}"
    end
  end

"##;

pub const SCRIPT: &str = r##"
got = [true, false].flat_map { |busy| [Article.joined(busy), Article.after_unless(busy), Article.after_if(busy), Article.otherwise(busy)] }
want = ["joined busy until noon", "after busy until noon", "past busy until noon", "else busy until noon", "none", "plain", "plain", "plain"]
raise got.inspect unless got == want
puts "ok"
"##;
