//! `config/storage.yml`, read when Roundhouse builds the app: the folder
//! of the Disk service each environment selects with
//! `config.active_storage.service`.
//!
//! ERB is not run. A root is read when it is literal YAML, or when its
//! tag is `Rails.root` or `Rails.root.join(...)` of literals. An
//! environment with any other root or service keeps the runtime's own.

use std::path::Path;

use serde_yaml_ng::Value;

use crate::vfs::Vfs;

/// Each environment's Disk root, relative to the app unless absolute.
pub(crate) fn storage_roots(vfs: &dyn Vfs, dir: &Path) -> Vec<(String, String)> {
    let Ok(yaml) = vfs.read_to_string(&dir.join("config/storage.yml")) else { return Vec::new() };
    let Ok(entries) = vfs.read_dir(&dir.join("config/environments")) else { return Vec::new() };
    let mut roots: Vec<(String, String)> = entries
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "rb"))
        .filter_map(|p| {
            let service = selected_service(&vfs.read_to_string(p).ok()?)?;
            Some((p.file_stem()?.to_string_lossy().to_string(), disk_root(&yaml, &service)?))
        })
        .collect();
    roots.sort();
    roots
}

/// The literal name in the last `config.active_storage.service =` line.
fn selected_service(text: &str) -> Option<String> {
    let value = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix("config.active_storage.service")?.trim_start().strip_prefix('='))
        .next_back()?;
    let value = value.split('#').next()?.trim();
    let name = value.strip_prefix(':').unwrap_or(value).trim_matches(['"', '\'']);
    let literal = value.starts_with([':', '"', '\'']) && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    literal.then(|| name.to_string())
}

fn disk_root(yaml: &str, service: &str) -> Option<String> {
    let (text, tags) = erb_as_placeholders(yaml)?;
    let mut doc: Value = serde_yaml_ng::from_str(&text).ok()?;
    doc.apply_merge().ok()?;
    let config = doc.get(service)?;
    if config.get("service")?.as_str()? != "Disk" {
        return None;
    }
    let root = config.get("root")?.as_str()?;
    let root = match tags.iter().enumerate().find_map(|(i, tag)| Some((tag, root.strip_prefix(&placeholder(i))?))) {
        Some((tag, rest)) if rest.is_empty() || rest.starts_with('/') => {
            let program = super::expr::ingest_ruby_program(tag, "config/storage.yml").ok()?;
            let base = super::view_paths::path_of(&program).ok()?;
            base.join(rest.trim_start_matches('/')).to_str()?.trim_end_matches('/').to_string()
        }
        _ => root.trim_end_matches('/').to_string(),
    };
    (!root.is_empty() && !root.contains(PLACEHOLDER)).then_some(root)
}

const PLACEHOLDER: &str = "__roundhouse_erb_";

fn placeholder(index: usize) -> String {
    format!("{PLACEHOLDER}{index}__")
}

/// The text with a placeholder for each output tag, and the tags' Ruby.
/// None when a control tag can change which services exist.
fn erb_as_placeholders(text: &str) -> Option<(String, Vec<&str>)> {
    let mut out = String::with_capacity(text.len());
    let mut tags = Vec::new();
    let mut rest = text;
    while let Some((before, tag)) = rest.split_once("<%") {
        let (code, after) = tag.split_once("%>")?;
        out.push_str(before);
        if let Some(code) = code.strip_prefix('=') {
            out.push_str(&placeholder(tags.len()));
            tags.push(code.trim());
        } else if !code.starts_with('#') {
            return None;
        }
        rest = after;
    }
    out.push_str(rest);
    Some((out, tags))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_root_is_read_from_the_forms_rails_apps_write() {
        for (root, want) in [
            (r#"<%= Rails.root.join("storage") %>"#, Some("storage")),
            (r#"<%= Rails.root.join("storage", "files") %>"#, Some("storage/files")),
            (r#""<%= Rails.root.join('storage') %>""#, Some("storage")),
            ("<%= Rails.root %>/storage/", Some("storage")),
            ("/data/uploads", Some("/data/uploads")),
            ("storage", Some("storage")),
            (r#"<%= ENV["UPLOADS"] %>"#, None),
            (r#"<%= ENV["VOLUME"] %>/uploads"#, None),
            (r#"/data/<%= Rails.env %>"#, None),
        ] {
            let yaml = format!("local:\n  service: Disk\n  root: {root}\n");
            assert_eq!(disk_root(&yaml, "local").as_deref(), want, "{root}");
        }
    }

    #[test]
    fn only_a_disk_service_has_a_root() {
        let yaml = "disk: &disk\n  service: Disk\n  root: files\ncopy:\n  <<: *disk\ns3:\n  service: S3\n  root: files\n  access_key_id: <%= ENV[\"KEY\"] %>\n";
        assert_eq!(disk_root(yaml, "copy").as_deref(), Some("files"));
        assert_eq!(disk_root(yaml, "s3"), None);
        assert_eq!(disk_root(yaml, "missing"), None);
        assert_eq!(disk_root(&format!("<% if ENV[\"X\"] %>\n{yaml}<% end %>\n"), "disk"), None);
    }

    #[test]
    fn a_selected_service_is_a_literal_name() {
        let service = |line: &str| selected_service(&format!("Rails.application.configure do\n  {line}\nend\n"));
        assert_eq!(service("config.active_storage.service = :local # disk").as_deref(), Some("local"));
        assert_eq!(service("config.active_storage.service = \"local\"").as_deref(), Some("local"));
        assert_eq!(service("# config.active_storage.service = :local"), None);
        assert_eq!(service("config.active_storage.service = ENV.fetch(\"SERVICE\", \"local\").to_sym"), None);
    }
}
