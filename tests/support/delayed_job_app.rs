//! `record.delay.message`, `Klass.delay.message` and `Delayed::Worker`'s settings, against what delayed_job 4.2.0 does with
//! the same app (`delayed_job/oracle.rb`), whose worker runs the rows the emitted program writes.

#[path = "prerequisite.rs"]
mod prerequisite;

use super::emit_and_run::{Overlay, empty_app, ruby};

pub const LOCK: &str = "GEM\n  remote: https://rubygems.org/\n  specs:\n    delayed_job (4.2.0)\n    delayed_job_active_record (4.1.11)\n      delayed_job (>= 3.0, < 5)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  delayed_job\n  delayed_job_active_record\n";

pub fn app() -> Overlay {
    let mut overlay = empty_app()
        .write("Gemfile.lock", LOCK)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("config/initializers/delayed_job_config.rb", include_str!("delayed_job/initializer.rb"))
        .write("db/schema.rb", include_str!("delayed_job/schema.rb"));
    for file in include_str!("delayed_job/app.rb").split("# file ").skip(1) {
        let (path, text) = file.split_once('\n').expect("a path, then the file");
        overlay = overlay.write(path, text);
    }
    overlay
}

/// The app with a `Slip` whose owner is of any class, and `Caller.call`.
pub fn owned(call: &str) -> Overlay {
    let columns = "create_table \"documents\", force: :cascade do |t|\n";
    let schema = include_str!("delayed_job/schema.rb").replacen(columns, &format!("{columns}    t.string \"owner_type\"\n    t.bigint \"owner_id\"\n"), 1);
    app()
        .write("app/models/slip.rb", "class Slip < ApplicationRecord\n  self.table_name = \"documents\"\n  belongs_to :owner, polymorphic: true, optional: true\nend\n")
        .write("app/models/caller.rb", &format!("class Caller\n  def self.call = {call}\n\n  def self.told\n    call.to_s\n  rescue NoMethodError\n    \"no name\"\n  end\n\n  def self.keep(owner) = Slip.create!(name: \"slip\", owner: owner)\nend\n"))
        .write("db/schema.rb", &schema)
}

pub const OWNER_SCRIPT: &str = "raise \"none yet\" unless Caller.told == \"\"\npaper = Document.create!(name: \"paper\")\nCaller.keep(paper)\nraise Caller.told unless Caller.told == \"paper\"\njob = paper.later\nslip = Caller.keep(job)\nraise Slip.find(slip.id).owner_type.to_s unless Slip.find(slip.id).owner_type == \"Delayed::Job\"\nraise Caller.told unless Caller.told == \"no name\"\nputs \"owner passed\"\n";

/// The lines of the gem's own run, then the rows its worker is given.
pub fn script() -> String {
    format!(
        "require \"json\"\nWANT = {:?}.split(\"\\n\")\nROWS = JSON.parse({:?})\ngot = Enqueuer.calls + Enqueuer.at_once\napart = WANT.zip(got).reject {{ |want, line| want == line }}\nraise apart.map {{ |want, line| \"want #{{want}}\\n got #{{line}}\" }}.join(\"\\n\") unless apart.empty? && got.size == WANT.size\nrows = Enqueuer.handlers\napart = ROWS.zip(rows).reject {{ |want, row| want == row }}\nraise apart.map {{ |want, row| \"want #{{want}}\\n got #{{row}}\" }}.join(\"\\n\") unless apart.empty? && rows.size == ROWS.size\nputs \"delayed_job passed\"\n",
        include_str!("delayed_job/gem.txt"),
        include_str!("delayed_job/rows.json")
    )
}

pub fn oracle(args: &[&str]) {
    let out = ruby()
        .args(["-W0", concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/delayed_job/oracle.rb")])
        .args(args)
        .output()
        .expect("ruby runs");
    if out.status.code() == Some(77) {
        prerequisite::missing(String::from_utf8_lossy(&out.stdout).trim());
        return;
    }
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}
