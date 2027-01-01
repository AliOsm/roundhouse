//! `tests/redis_forms.rb` and `tests/redis_namespace_forms.rb` against a real Redis: the gems under CRuby, and
//! `runtime/gems/{redis,connection_pool}` compiled by Spinel.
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

const FORMS: [(&str, &str); 2] = [
    ("redis_forms.rb", include_str!("redis_forms.expected")),
    ("redis_namespace_forms.rb", include_str!("redis_namespace_forms.expected")),
];

fn answers(mut program: Command, expected: &str) {
    let run = program.env("REDIS_URL", required_env("SIDEKIQ_LIVE_REDIS_URL", "a scratch Redis database")).output().expect("run the forms");
    assert!(run.status.success(), "{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), expected);
}

#[test]
#[ignore = "requires a Redis server and the gems, run in the sidekiq-live CI job"]
fn the_gems_answer_the_forms() {
    for (forms, expected) in FORMS {
        let mut ruby = Command::new("ruby");
        ruby.arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(forms));
        answers(ruby, expected);
    }
}

#[test]
#[ignore = "requires a Redis server and the Spinel toolchain, run in the sidekiq-live CI job"]
fn the_ports_answer_the_forms_on_spinel() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let package = required_env("SPINEL_REDIS_DIR", "a checkout of spinel-redis");
    for (forms, expected) in FORMS {
        let dir = std::env::temp_dir().join(format!("roundhouse-{forms}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        for (port, name) in [("redis/redis.rb", "redis_gem.rb"), ("redis/namespace.rb", "namespace_gem.rb"), ("connection_pool/connection_pool.rb", "pool_gem.rb")] {
            std::fs::copy(root.join("runtime/gems").join(port), dir.join(name)).expect("copy");
        }
        let source = std::fs::read_to_string(root.join("tests").join(forms))
            .expect("read")
            .replacen("require \"redis\"", "require_relative \"redis_gem\"", 1)
            .replacen("require \"redis-namespace\"", "require_relative \"redis_gem\"\nrequire_relative \"namespace_gem\"", 1)
            .replacen("require \"connection_pool\"", "require \"timeout\"\nrequire_relative \"pool_gem\"", 1);
        std::fs::write(dir.join("forms.rb"), source).expect("write");
        let build = Command::new("spinel").args(["forms.rb", "-I", &package, "-O", "0", "-o", "forms"]).current_dir(&dir).output().expect("spinel is on PATH");
        assert!(build.status.success(), "{}{}", String::from_utf8_lossy(&build.stdout), String::from_utf8_lossy(&build.stderr));
        answers(Command::new(dir.join("forms")), expected);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
