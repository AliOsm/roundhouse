//! `queue_adapter = :solid_queue`, by environment, with the database its tables are in (`runtime/spinel/solid_queue_store.rb`). What is
//! not read is warned of, and that environment's jobs wait in the process that sends them.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_yaml_ng::Value;

use crate::app::SolidQueueConfig;
use crate::database::{Database, DatabaseAdapter};
use crate::vfs::Vfs;

/// solid_queue's own default.
const THREADS: i64 = 3;

/// `every`: ApplicationJob's own adapter is solid_queue, whatever an environment sets.
pub fn read<V: Vfs + ?Sized>(vfs: &V, dir: &Path, databases: &[Database], every: bool, tables: &dyn Fn(&str) -> bool) -> (Vec<SolidQueueConfig>, Vec<String>) {
    let mut envs: Vec<String> = databases.iter().map(|d| d.env.clone()).collect();
    envs.dedup();
    let (mut out, mut refused) = (Vec::new(), Vec::new());
    for env in envs {
        let mut files = vec![dir.join("config/application.rb"), dir.join(format!("config/environments/{env}.rb"))];
        let initializers = dir.join("config/initializers");
        if vfs.is_dir(&initializers) {
            files.extend(super::app::read_rb_files(vfs, &initializers).unwrap_or_default());
        }
        let text: Vec<String> = files.iter().filter_map(|f| vfs.read_to_string(f).ok()).collect();
        let lines = || text.iter().flat_map(|t| t.lines()).map(str::trim).filter(|l| !l.starts_with('#'));
        let adapter = lines().filter_map(super::app::queue_adapter_line).last().flatten();
        if !every && adapter.as_deref() != Some("solid_queue") {
            continue;
        }
        let setting: Vec<&str> = lines().filter(|l| l.contains("config.solid_queue.")).collect();
        match config(vfs, dir, &env, &setting, databases, tables) {
            Ok(config) => out.push(config),
            Err(why) => refused.push(format!(
                "{why}: in {env} its jobs wait in the process that sends them, not in solid_queue's tables, so a restart loses them, and no other process runs them"
            )),
        }
    }
    (out, refused)
}

fn config<V: Vfs + ?Sized>(
    vfs: &V,
    dir: &Path,
    env: &str,
    settings: &[&str],
    databases: &[Database],
    tables: &dyn Fn(&str) -> bool,
) -> Result<SolidQueueConfig, String> {
    static CONNECTS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^config\.solid_queue\.connects_to\s*=\s*\{\s*database:\s*\{\s*writing:\s*:(\w+)\s*(?:,\s*reading:\s*:\w+\s*)?\}\s*\}\s*(?:#.*)?$").unwrap());
    static PRESERVES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^config\.solid_queue\.preserve_finished_jobs\s*=\s*(true|false)\s*(?:#.*)?$").unwrap());
    static CLEARS_AFTER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^config\.solid_queue\.clear_finished_jobs_after\s*=\s*([\d_]+)(?:\.(second|minute|hour|day|week)s?)?\s*(?:#.*)?$").unwrap());
    let (mut name, mut preserves_finished, mut clears_after) = (None, true, 86_400.0);
    for line in settings {
        // Logging, and the poller's own error handler, decide nothing of what is kept.
        let known = ["config.solid_queue.logger", "config.solid_queue.silence_polling", "config.solid_queue.on_thread_error"];
        if let Some(found) = CONNECTS.captures(line) {
            name = Some(found[1].to_string());
        } else if let Some(found) = PRESERVES.captures(line) {
            preserves_finished = &found[1] == "true";
        } else if let Some((found, count)) = CLEARS_AFTER.captures(line).and_then(|f| Some((f.get(2), f[1].replace('_', "").parse::<f64>().ok()?))) {
            let unit = match found.map(|unit| unit.as_str()) {
                Some("minute") => 60.0,
                Some("hour") => 3_600.0,
                Some("day") => 86_400.0,
                Some("week") => 604_800.0,
                _ => 1.0,
            };
            clears_after = count * unit;
        } else if !known.iter().any(|k| line.starts_with(k)) {
            return Err(format!("`{line}` is not carried"));
        }
    }
    let named = name.as_ref().map_or_else(|| "the primary".to_string(), |n| format!("`{n}`"));
    let found = databases
        .iter()
        .find(|d| d.env == env && name.as_ref().map_or(d.primary, |n| &d.name == n))
        .filter(|d| d.adapter == DatabaseAdapter::Sqlite3)
        .ok_or_else(|| format!("{named} is not a SQLite database of config/database.yml"))?;
    let database_file = if found.primary {
        if !tables("solid_queue_jobs") {
            return Err("the app's schema has no `solid_queue_jobs`, and `config.solid_queue.connects_to` names no other database".to_string());
        }
        None
    } else {
        let file = found.database.clone().filter(|f| !f.is_empty() && f != ":memory:" && !f.starts_with("file:"));
        Some(file.ok_or_else(|| format!("{named} does not name its file"))?)
    };
    let section = |file: &str| -> Option<Value> {
        let text = vfs.read_to_string(&dir.join(file)).ok()?;
        // `<% if … %>`: whether what it holds is there at all isn't known.
        if text.split("<%").skip(1).any(|tag| !tag.starts_with(['=', '#', '%'])) {
            return None;
        }
        let (text, _) = super::cable_yml::mark_erb(&text);
        let mut doc = serde_yaml_ng::from_str::<Value>(&text).ok()?;
        doc.apply_merge().ok()?;
        Some(doc.get(env).cloned().unwrap_or(doc))
    };
    let workers: Vec<(Vec<String>, i64)> = section("config/queue.yml")
        .and_then(|s| Some(s.get("workers")?.as_sequence()?.iter().map(worker).collect()))
        .filter(|workers: &Vec<_>| !workers.is_empty())
        .unwrap_or_else(|| vec![(vec!["*".to_string()], THREADS)]);
    let clears_finished = section("config/recurring.yml").and_then(|s| {
        s.as_mapping()?
            .values()
            .find(|t| t.get("command").and_then(Value::as_str).is_some_and(clears))
            .and_then(|t| super::recurring_schedule::every(t.get("schedule")?.as_str()?).ok())
    });
    Ok(SolidQueueConfig { env: env.to_string(), database_file, workers, clears_finished, preserves_finished, clears_after })
}

/// The command of Rails' own config/recurring.yml, which the store runs by itself.
pub(super) fn clears(command: &str) -> bool {
    static OWN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*SolidQueue::Job\.clear_finished_in_batches(?:\(\s*(?:sleep_between_batches:\s*[\d.]+\s*)?\))?\s*$").unwrap());
    OWN.is_match(command)
}

/// One of config/queue.yml's workers. Its processes are more of its threads here, where one process runs the jobs.
fn worker(w: &Value) -> (Vec<String>, i64) {
    let count = |key: &str| w.get(key).and_then(Value::as_i64).filter(|n| *n > 0);
    let name = |q: &Value| q.as_str().map(|q| q.trim().to_string());
    let queues = match w.get("queues") {
        Some(Value::Sequence(names)) => names.iter().map(name).collect::<Option<Vec<String>>>(),
        Some(one) => name(one).map(|q| vec![q]),
        None => None,
    };
    // A name that ERB works out isn't known, and a queue no worker reads is never run.
    let queues = queues.filter(|names| !names.is_empty() && !names.iter().any(|q| super::cable_yml::erb_index(q).is_some()));
    (queues.unwrap_or_else(|| vec!["*".to_string()]), count("threads").unwrap_or(THREADS) * count("processes").unwrap_or(1))
}
