//! `tests/redis_forms.rb` against a real Redis: redis-rb under CRuby, and `runtime/gems/redis` compiled by Spinel.
//!
//!   SIDEKIQ_LIVE_REDIS_URL=redis://127.0.0.1:6379/15 \
//!   SPINEL_REDIS_DIR=/path/to/spinel-redis \
//!   cargo test --test redis_forms -- --ignored --nocapture --test-threads=1

use std::path::Path;
use std::process::Command;

fn required_env(name: &str, what: &str) -> String {
    match std::env::var(name) {
        Ok(v) if !v.is_empty() => v,
        _ => panic!("{name} must name {what}; this gate fails rather than skips without it"),
    }
}

fn answers(mut program: Command) {
    let run = program.env("REDIS_URL", required_env("SIDEKIQ_LIVE_REDIS_URL", "a scratch Redis database")).output().expect("run the forms");
    assert!(run.status.success(), "{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), include_str!("redis_forms.expected"));
}

#[test]
#[ignore = "requires a Redis server and the redis gem, run in the sidekiq-live CI job"]
fn redis_rb_answers_the_forms() {
    let mut ruby = Command::new("ruby");
    ruby.arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/redis_forms.rb"));
    answers(ruby);
}

#[test]
#[ignore = "requires a Redis server and the Spinel toolchain, run in the sidekiq-live CI job"]
fn the_port_answers_the_forms_on_spinel() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("roundhouse-redis-forms-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::copy(root.join("runtime/gems/redis/redis.rb"), dir.join("redis_gem.rb")).expect("copy");
    let forms = std::fs::read_to_string(root.join("tests/redis_forms.rb")).expect("read").replacen("require \"redis\"", "require_relative \"redis_gem\"", 1);
    std::fs::write(dir.join("forms.rb"), forms).expect("write");
    let package = required_env("SPINEL_REDIS_DIR", "a checkout of spinel-redis");
    let build = Command::new("spinel").args(["forms.rb", "-I", &package, "-O", "0", "-o", "forms"]).current_dir(&dir).output().expect("spinel is on PATH");
    assert!(build.status.success(), "{}{}", String::from_utf8_lossy(&build.stdout), String::from_utf8_lossy(&build.stderr));
    answers(Command::new(dir.join("forms")));
    let _ = std::fs::remove_dir_all(&dir);
}
