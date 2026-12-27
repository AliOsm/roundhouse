//! `record.delay.message`, `Klass.delay.message` and `Delayed::Worker`'s settings, against what delayed_job 4.2.0 does with
//! the same app (`delayed_job/oracle.rb`), whose worker then runs the rows the emitted program wrote.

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

const ROWS: &str = "handlers ";

pub fn script() -> String {
    format!(
        "require \"json\"\nWANT = {:?}.split(\"\\n\")\ngot = Enqueuer.calls + Enqueuer.at_once\napart = WANT.zip(got).reject {{ |want, line| want == line }}\nraise apart.map {{ |want, line| \"want #{{want}}\\n got #{{line}}\" }}.join(\"\\n\") unless apart.empty? && got.size == WANT.size\nputs \"{ROWS}\" + JSON.generate(Enqueuer.handlers)\n",
        include_str!("delayed_job/gem.txt")
    )
}

/// The gem's own worker, given the rows a run of [`script`] printed.
pub fn worker_runs(stdout: &str) {
    let rows = stdout.lines().find_map(|line| line.strip_prefix(ROWS)).expect("the rows are printed");
    let file = std::env::temp_dir().join(format!("roundhouse-delayed-job-{}.json", std::process::id()));
    std::fs::write(&file, rows).unwrap();
    oracle(&["--work", file.to_str().unwrap()]);
    let _ = std::fs::remove_file(file);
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
