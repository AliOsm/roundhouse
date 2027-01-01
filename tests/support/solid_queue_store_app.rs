//! An app on solid_queue that names none of its classes: its jobs are rows of solid_queue's tables. What the rows hold is
//! solid_queue 1.7.2's on Rails 8.1. Shared by `emit_and_run::solid_queue_store` (ruby) and `spinel_toolchain::solid_queue_store`.

use super::emit_and_run;

const TITLE_JOB: &str = "class TitleJob < ApplicationJob\n  queue_as :titles\n\n  def perform(title)\n    raise ArgumentError, \"no \" + title if title == \"bad\"\n    Article.create!(title: title, body: \"written by a job\")\n  end\nend\n";
const SENDER: &str = "class Sender\n  def self.now(title)\n    TitleJob.perform_later(title.to_s)\n  end\n\n  def self.hour_later\n    TitleJob.set(wait: 1.hour).perform_later(\"later\")\n  end\n\n  def self.rolled_back\n    Article.transaction do\n      TitleJob.perform_later(\"rolled back\")\n      raise ActiveRecord::Rollback\n    end\n  end\nend\n";

fn base(connects: &str) -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/jobs/title_job.rb", TITLE_JOB)
        .write("app/models/sender.rb", SENDER)
        .edit("config/application.rb", "    config.load_defaults 8.1\n", &format!("    config.load_defaults 8.1\n    config.active_job.queue_adapter = :solid_queue\n{connects}"))
        .edit("config/environments/production.rb", "  config.solid_queue.connects_to = { database: { writing: :queue } }\n", "")
}

/// A database of the queue's own, as Rails' template sets production.
pub fn own_database() -> emit_and_run::Overlay {
    let env = |name: &str| format!("{name}:\n  primary:\n    <<: *default\n    database: storage/{name}.sqlite3\n  queue:\n    <<: *default\n    database: storage/queue.sqlite3\n    migrations_paths: db/queue_migrate\n\n");
    base("    config.solid_queue.connects_to = { database: { writing: :queue } }\n")
        .write("config/database.yml", &format!("default: &default\n  adapter: sqlite3\n  timeout: 5000\n\n{}{}{}", env("development"), env("test"), env("production")))
}

pub const OWN_DATABASE: &str = r##"
def check(name, got, want)
  raise "#{name}: #{got.inspect}" unless got == want
end
store = SolidQueueStore.current
db = nil
count = ->(table) { db.get_first_value("SELECT COUNT(*) FROM solid_queue_" + table).to_i }

# No server has started: what is sent is stored, and not run here.
Sender.now("o'ne")
Sender.hour_later
Sender.rolled_back
db = SQLite3::Database.new("storage/queue.sqlite3")
check("stored", [count.call("jobs"), count.call("ready_executions"), count.call("scheduled_executions"), Article.count], [3, 2, 1, 0])
row = db.get_first_row("SELECT queue_name, class_name, priority, arguments FROM solid_queue_jobs ORDER BY id LIMIT 1")
check("row", [row[0].to_s, row[1].to_s, row[2].to_i, JSON.parse(row[3].to_s)["arguments"]], ["titles", "TitleJob", 0, ["o'ne"]])

check("ran", store.drain, 2)
check("notes", Article.order(:id).map(&:title), ["o'ne", "rolled back"])
check("kept", [count.call("jobs WHERE finished_at IS NOT NULL"), count.call("ready_executions"), count.call("claimed_executions"), count.call("processes")], [2, 0, 0, 1])

db.execute("UPDATE solid_queue_scheduled_executions SET scheduled_at = '2026-01-01 00:00:00.000000'")
check("due", [store.drain, count.call("scheduled_executions"), Article.count], [1, 0, 3])

Sender.now("bad")
store.drain
error = JSON.parse(db.get_first_value("SELECT error FROM solid_queue_failed_executions").to_s)
check("failed", [error["exception_class"], error["message"]], ["ArgumentError", "no bad"])

# What a process that died had claimed is failed, and what one that stops had is another's to run.
Sender.now("lost")
store.claim
db.execute("UPDATE solid_queue_processes SET last_heartbeat_at = '2026-01-01 00:00:00.000000'")
other = SolidQueueStore.configured
other.beat
check("pruned", [other.prune, count.call("failed_executions"), count.call("claimed_executions"), count.call("processes")], [1, 2, 0, 1])
db.execute("INSERT INTO solid_queue_pauses (queue_name, created_at) VALUES ('titles', '2026-01-01 00:00:00.000000')")
Sender.now("paused")
check("paused", [other.drain, count.call("ready_executions")], [0, 1])
db.execute("DELETE FROM solid_queue_pauses")

store.start
60.times do
  break if count.call("ready_executions") == 0 && count.call("claimed_executions") == 0
  sleep 0.1
end
check("served", Article.last.title, "paused")
store.release
Sender.now("after")
sleep 0.3
check("stopped", count.call("ready_executions"), 1)
db.execute("UPDATE solid_queue_jobs SET finished_at = '2026-01-01 00:00:00.000000' WHERE finished_at IS NOT NULL")
store.clear_finished
check("cleared", count.call("jobs"), 3)
puts "the queue's rows passed"
"##;

/// The tables in the app's own schema, where a transaction takes the jobs sent in it with it.
pub fn app_database() -> emit_and_run::Overlay {
    let queue = std::fs::read_to_string(roundhouse::fixtures::real_blog().join("db/queue_schema.rb")).unwrap();
    let (_, tables) = queue.split_once(" do\n").unwrap();
    base("").edit("db/schema.rb", "  create_table \"articles\"", &format!("{}\n  create_table \"articles\"", tables.trim_end().trim_end_matches("end")))
}

pub const APP_DATABASE: &str = r##"
def count(table)
  ActiveRecord::Base.connection.select_value("SELECT COUNT(*) FROM solid_queue_" + table).to_i
end
Sender.now("one")
Sender.rolled_back
Sender.hour_later
raise "stored: #{count("jobs")}" unless [count("jobs"), count("ready_executions"), count("scheduled_executions")] == [2, 1, 1]
ran = SolidQueueStore.current.drain
raise "ran: #{ran}" unless ran == 1 && Article.first.title == "one" && count("jobs WHERE finished_at IS NOT NULL") == 1
puts "the queue's rows passed"
"##;
