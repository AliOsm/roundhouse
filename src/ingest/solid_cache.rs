//! `config.cache_store = :solid_cache_store`, by environment, with what config/cache.yml gives the store and the database it writes
//! to (`runtime/spinel/solid_cache.rb`). What is not read is warned of, and that environment's cache stays in the process.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_yaml_ng::Value;

use crate::app::SolidCacheConfig;
use crate::database::{Database, DatabaseAdapter};
use crate::diagnostic::{Diagnostic, Severity};
use crate::vfs::Vfs;

pub fn read<V: Vfs + ?Sized>(vfs: &V, dir: &Path, databases: &[Database], tables: &dyn Fn(&str) -> bool) -> Vec<SolidCacheConfig> {
    let mut envs: Vec<String> = databases.iter().map(|d| d.env.clone()).collect();
    envs.dedup();
    let app = store_of(&vfs.read_to_string(&dir.join("config/application.rb")).unwrap_or_default());
    let text = ["config/cache.yml", "config/solid_cache.yml"].iter().find_map(|f| vfs.read_to_string(&dir.join(f)).ok()).unwrap_or_default();
    let mut out = Vec::new();
    for env in envs {
        let own = store_of(&vfs.read_to_string(&dir.join(format!("config/environments/{env}.rb"))).unwrap_or_default());
        let store = if own == Store::Unnamed { app } else { own };
        let found = match store {
            Store::Solid => section(&text, &env, databases, tables),
            Store::Unread => Err("`config.cache_store` is not `:solid_cache_store` alone, in one statement".to_string()),
            Store::Unnamed | Store::Other => continue,
        };
        match found {
            Ok(config) => out.push(config),
            Err(why) => warn(format!("{why}: Rails.cache stays in each process in {env}")),
        }
    }
    out
}

fn warn(detail: String) {
    let mut d = Diagnostic::unsupported(crate::span::Span::synthetic(), None, "solid_cache", detail);
    d.severity = Severity::Warning;
    super::prism::push(d);
}

#[derive(Clone, Copy, PartialEq)]
enum Store {
    Unnamed,
    Other,
    Solid,
    /// solid_cache with options of its own, or beside another store.
    Unread,
}

fn store_of(text: &str) -> Store {
    static SETTING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:Rails\.application\.)?config\.cache_store\s*=\s*(.*?)\s*(?:#.*)?$").unwrap());
    let given: Vec<&str> = text.lines().filter_map(|line| SETTING.captures(line).map(|c| c.get(1).unwrap().as_str())).collect();
    match given.as_slice() {
        [] => Store::Unnamed,
        [":solid_cache_store"] => Store::Solid,
        given if given.iter().any(|g| g.contains("solid_cache_store")) => Store::Unread,
        _ => Store::Other,
    }
}

fn section(text: &str, env: &str, databases: &[Database], tables: &dyn Fn(&str) -> bool) -> Result<SolidCacheConfig, String> {
    // A tag that writes nothing decides what does (`<% if … %>`).
    static CONTROL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<%[^=#%]").unwrap());
    if CONTROL.is_match(text) {
        return Err("config/cache.yml has ERB that decides what it holds".to_string());
    }
    let (text, tags) = super::cable_yml::mark_erb(text);
    let mut doc = serde_yaml_ng::from_str::<Value>(&text).map_err(|_| "config/cache.yml is not YAML once its ERB is set aside".to_string())?;
    doc.apply_merge().map_err(|e| format!("config/cache.yml: {e}"))?;
    let none = Value::Mapping(Default::default());
    // `config_for`: the environment's section, over `shared:` where there is one.
    if doc.get("shared").is_some() {
        return Err("config/cache.yml has a `shared:` section".to_string());
    }
    let section = doc.get(env).filter(|v| !v.is_null()).unwrap_or(&none);
    let value = |v: &Value| -> Option<Value> {
        let Value::String(s) = v else { return Some(v.clone()) };
        match super::cable_yml::erb_index(s) {
            None => Some(v.clone()),
            Some(i) if *s == super::cable_yml::marker(i) => evaluate(tags.get(i)?, env),
            Some(_) => None,
        }
    };
    const READ: [&str; 2] = ["database", "store_options"];
    let Value::Mapping(entries) = section else { return Err("config/cache.yml's section is not a mapping".to_string()) };
    for (key, given) in entries {
        let key = key.as_str().unwrap_or_default();
        let unset = matches!(value(given), Some(Value::Null | Value::Bool(false)));
        if !READ.contains(&key) && !unset {
            return Err(format!("config/cache.yml's `{key}:` is not carried"));
        }
    }
    let database = match section.get("database").map(&value) {
        None | Some(Some(Value::Null)) => None,
        Some(Some(Value::String(name))) => Some(name),
        Some(_) => return Err("config/cache.yml's `database:` is not a name written out".to_string()),
    };
    let found = databases.iter().find(|d| d.env == env && database.as_ref().map_or(d.primary, |name| &d.name == name));
    let named = database.as_ref().map_or_else(|| "the primary".to_string(), |name| format!("`{name}`"));
    let Some(found) = found.filter(|d| d.adapter == DatabaseAdapter::Sqlite3) else {
        return Err(format!("{named} is not a SQLite database of config/database.yml"));
    };
    let database_file = if found.primary {
        if !tables("solid_cache_entries") {
            return Err("the app's schema has no `solid_cache_entries`, and config/cache.yml names no other database".to_string());
        }
        None
    } else {
        let file = found.database.clone().filter(|f| !f.is_empty() && f != ":memory:" && !f.starts_with("file:"));
        Some(file.ok_or_else(|| format!("{named} does not name its file"))?)
    };
    let mut config = SolidCacheConfig { env: env.to_string(), database_file, namespace: String::new(), max_age: 1_209_600, max_size: -1, max_entries: -1, batch: 100 };
    let options = match section.get("store_options") {
        None | Some(Value::Null) => return Ok(config),
        Some(Value::Mapping(options)) => options,
        Some(_) => return Err("config/cache.yml's `store_options:` is not written out".to_string()),
    };
    for (key, given) in options {
        let key = key.as_str().unwrap_or_default();
        let given = value(given).ok_or_else(|| format!("config/cache.yml's `{key}:` is not a value written out"))?;
        let number = || match &given {
            Value::Null => Ok(-1),
            Value::Number(n) => n.as_i64().filter(|n| *n >= 0).ok_or(()),
            _ => Err(()),
        }
        .map_err(|()| format!("config/cache.yml's `{key}:` is not a whole number"));
        match key {
            "namespace" => match &given {
                Value::Null => {}
                Value::String(name) => config.namespace = name.clone(),
                _ => return Err("config/cache.yml's `namespace:` is not a String".to_string()),
            },
            "max_age" => config.max_age = number()?,
            "max_size" => config.max_size = number()?,
            "max_entries" => config.max_entries = number()?,
            "expiry_batch_size" => config.batch = number()?.max(1),
            _ => return Err(format!("config/cache.yml's `store_options: {key}:` is not carried")),
        }
    }
    Ok(config)
}

/// The ERB the gem's own template writes: a number with a unit, the environment, and a default for an `ENV` read.
fn evaluate(code: &str, env: &str) -> Option<Value> {
    let code = code.trim();
    if matches!(code, "Rails.env" | "Rails.env.to_s") {
        return Some(Value::String(env.to_string()));
    }
    let code = code.strip_suffix(".to_i").unwrap_or(code);
    let (amount, unit) = code.split_once('.').unwrap_or((code, ""));
    let amount: i64 = amount.replace('_', "").parse().ok()?;
    let unit = match unit.trim_end_matches('s') {
        "" | "second" | "byte" => 1,
        "minute" => 60,
        "hour" => 3_600,
        "day" => 86_400,
        "week" => 604_800,
        "month" => 2_629_746,
        "year" => 31_556_952,
        "kilobyte" => 1 << 10,
        "megabyte" => 1 << 20,
        "gigabyte" => 1 << 30,
        "terabyte" => 1 << 40,
        _ => return None,
    };
    Some(Value::Number(amount.checked_mul(unit)?.into()))
}
