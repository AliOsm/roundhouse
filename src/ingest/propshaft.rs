use std::collections::BTreeMap;
use crate::det::HashSet;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use ruby_prism::{Node, Visit};
use sha1::{Digest, Sha1};

use super::util::{constant_id_str, flatten_statements, string_value};
use super::{IngestError, IngestResult};
use crate::app::Integrity;
use crate::vfs::Vfs;

static CSS_URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"url\(\s*["']?([^"'\s?#)]+)([#?][^"')]+)?\s*["']?\)"#).unwrap());
static JS_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"RAILS_ASSET_URL\(\s*["']?([^"'\s?#)]+)([#?][^"')]+)?\s*["']?\)"#).unwrap()
});
static PRE_DIGESTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"-[0-9a-zA-Z_-]{7,128}\.digested").unwrap());
static EXTENSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.([0-9A-Za-z_]+(\.map)?)$").unwrap());
static SOURCE_MAP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(//|/\*)# sourceMappingURL=(.+\.map)(\s*?\*/)?\s*?(\n?)$").unwrap()
});

fn version_call(node: &Node<'_>) -> bool {
    let Some(call) = node.as_call_node() else {
        return false;
    };
    constant_id_str(&call.name()) == "version="
        && call
            .receiver()
            .and_then(|r| r.as_call_node())
            .is_some_and(|assets| {
                constant_id_str(&assets.name()) == "assets"
                    && assets
                        .receiver()
                        .and_then(|r| r.as_call_node())
                        .is_some_and(|config| constant_id_str(&config.name()) == "config")
            })
}

fn version_statements(
    nodes: Vec<Node<'_>>,
    value: &mut String,
    read: &mut usize,
) -> Result<(), String> {
    for node in nodes {
        if let Some(class) = node.as_class_node() {
            version_statements(
                class.body().map(flatten_statements).unwrap_or_default(),
                value,
                read,
            )?;
        } else if let Some(module) = node.as_module_node() {
            version_statements(
                module.body().map(flatten_statements).unwrap_or_default(),
                value,
                read,
            )?;
        } else if version_call(&node) {
            let arg = node
                .as_call_node()
                .unwrap()
                .arguments()
                .and_then(|a| a.arguments().iter().next())
                .ok_or("asset version has no value")?;
            *value = if arg.as_nil_node().is_some() {
                String::new()
            } else {
                string_value(&arg)
                    .ok_or("Propshaft asset version is not a literal String or nil")?
            };
            *read += 1;
        } else if let Some(call) = node.as_call_node()
            && constant_id_str(&call.name()) == "configure"
            && call
                .receiver()
                .and_then(|r| r.as_call_node())
                .is_some_and(|r| constant_id_str(&r.name()) == "application")
        {
            let body = call
                .block()
                .and_then(|b| b.as_block_node())
                .and_then(|b| b.body());
            version_statements(
                body.map(flatten_statements).unwrap_or_default(),
                value,
                read,
            )?;
        }
    }
    Ok(())
}

fn apply_version_file<V: Vfs + ?Sized>(
    vfs: &V,
    path: &Path,
    value: &mut String,
) -> IngestResult<()> {
    if !vfs.exists(path) {
        return Ok(());
    }
    let bytes = vfs.read(path)?;
    let parsed = super::prism::parse(&bytes, &path.display().to_string());
    struct Count(usize);
    impl<'pr> Visit<'pr> for Count {
        fn visit_call_node(&mut self, call: &ruby_prism::CallNode<'pr>) {
            if version_call(&call.as_node()) {
                self.0 += 1;
            }
            ruby_prism::visit_call_node(self, call);
        }
    }
    let mut count = Count(0);
    count.visit(&parsed.node());
    let mut read = 0;
    let program = parsed.node().as_program_node().unwrap();
    version_statements(
        program.statements().body().iter().collect(),
        value,
        &mut read,
    )
    .and_then(|()| {
        if count.0 == read {
            Ok(())
        } else {
            Err("Propshaft asset version is outside a supported boot body".to_string())
        }
    })
    .map_err(|message| IngestError::Unsupported {
        file: path.display().to_string(),
        message,
    })
}

pub(super) fn read_version<V: Vfs + ?Sized>(vfs: &V, dir: &Path) -> IngestResult<String> {
    let mut base = "1".to_string();
    apply_version_file(vfs, &dir.join("config/application.rb"), &mut base)?;
    let mut environments = vec![None];
    let environment_dir = dir.join("config/environments");
    if vfs.is_dir(&environment_dir) {
        let mut files = vfs.read_dir(&environment_dir)?;
        files.sort();
        environments.extend(
            files
                .into_iter()
                .filter(|path| path.extension().is_some_and(|ext| ext == "rb"))
                .map(Some),
        );
    }
    let mut initializers = Vec::new();
    let init_dir = dir.join("config/initializers");
    if vfs.is_dir(&init_dir) {
        initializers.extend(super::app::read_rb_files(vfs, &init_dir)?);
    }
    let mut versions = HashSet::default();
    for environment in environments {
        let mut value = base.clone();
        if let Some(path) = environment {
            apply_version_file(vfs, &path, &mut value)?;
        }
        for path in &initializers {
            apply_version_file(vfs, path, &mut value)?;
        }
        versions.insert(value);
    }
    if versions.len() != 1 {
        return Err(IngestError::Unsupported { file: environment_dir.display().to_string(), message: "environment-dependent Propshaft asset versions cannot share one compiled asset table".to_string() });
    }
    Ok(versions.into_iter().next().unwrap())
}

fn collect<V: Vfs + ?Sized>(
    vfs: &V,
    root: &Path,
    dir: &Path,
    assets: &mut BTreeMap<String, Vec<u8>>,
) -> IngestResult<()> {
    let mut entries = vfs.read_dir(dir)?;
    entries.sort();
    for path in entries {
        if vfs.is_symlink(&path) {
            continue;
        }
        if vfs.is_dir(&path) {
            collect(vfs, root, &path, assets)?;
        } else if !path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with('.'))
        {
            let logical = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if !assets.contains_key(&logical) {
                assets.insert(logical, vfs.read(&path)?);
            }
        }
    }
    Ok(())
}

fn resolve(directory: &str, name: &str) -> Option<String> {
    let path = if name.starts_with('/') {
        PathBuf::from(name.trim_start_matches('/'))
    } else {
        Path::new(directory).join(name)
    };
    let mut parts = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => parts.push(name.to_string_lossy().to_string()),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => (),
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

fn pattern(logical: &str) -> Option<(&'static Regex, bool)> {
    if logical.ends_with(".css") {
        Some((&CSS_URL, true))
    } else if logical.ends_with(".js") || logical.ends_with(".mjs") {
        Some((&JS_URL, false))
    } else {
        None
    }
}

fn ignored(name: &str, css: bool) -> bool {
    name.starts_with("%23")
        || name.starts_with("//")
        || if css {
            ["data:", "http:", "https:"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
        } else {
            ["data", "http"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
        }
}

fn referenced(
    logical: &str,
    assets: &BTreeMap<String, Vec<u8>>,
    seen: &mut HashSet<String>,
    refs: &mut Vec<String>,
) {
    let Some(bytes) = assets.get(logical) else {
        return;
    };
    let Some((regex, css)) = pattern(logical) else {
        return;
    };
    let text = String::from_utf8_lossy(bytes);
    let directory = Path::new(logical)
        .parent()
        .unwrap_or(Path::new(""))
        .to_string_lossy();
    for captures in regex.captures_iter(&text) {
        let name = &captures[1];
        if ignored(name, css) {
            continue;
        }
        if let Some(path) = resolve(&directory, name)
            && assets.contains_key(&path)
            && seen.insert(path.clone())
        {
            refs.push(path.clone());
            referenced(&path, assets, seen, refs);
        }
    }
}

fn digested_paths(assets: &BTreeMap<String, Vec<u8>>, version: &str) -> BTreeMap<String, String> {
    assets
        .iter()
        .map(|(logical, bytes)| {
            if PRE_DIGESTED.is_match(logical) {
                return (logical.clone(), logical.clone());
            }
            let mut hash = Sha1::new();
            hash.update(bytes);
            if pattern(logical).is_some() {
                let mut refs = Vec::new();
                referenced(logical, assets, &mut HashSet::default(), &mut refs);
                for path in refs {
                    hash.update(&assets[&path]);
                }
            }
            hash.update(version.as_bytes());
            let digest = format!("{:x}", hash.finalize());
            let path = EXTENSION
                .replace(logical, |captures: &regex::Captures<'_>| {
                    format!("-{}{}", &digest[..8], &captures[0])
                })
                .into_owned();
            (logical.clone(), path)
        })
        .collect()
}

fn compile(logical: &str, bytes: &[u8], paths: &BTreeMap<String, String>) -> Vec<u8> {
    let Some((regex, css)) = pattern(logical) else {
        return bytes.to_vec();
    };
    // Each byte that is no UTF-8 stands as the character of its number in a private plane, and goes back as the byte.
    let text = &readable(bytes);
    let stray = std::str::from_utf8(bytes).is_err();
    let directory = Path::new(logical)
        .parent()
        .unwrap_or(Path::new(""))
        .to_string_lossy();
    let compiled = regex.replace_all(text, |captures: &regex::Captures<'_>| {
        let name = &captures[1];
        if ignored(name, css) {
            return captures[0].to_string();
        }
        let path = resolve(&directory, name).and_then(|path| paths.get(&path));
        let url = path
            .map(|path| {
                format!(
                    "/assets/{path}{}",
                    captures.get(2).map(|m| m.as_str()).unwrap_or("")
                )
            })
            .unwrap_or_else(|| name.to_string());
        if css {
            format!("url({url:?})")
        } else {
            format!("{url:?}")
        }
    });
    SOURCE_MAP
        .replace_all(&compiled, |captures: &regex::Captures<'_>| {
            let name = captures[2].split("/assets/").last().unwrap();
            let path = resolve(&directory, name).and_then(|path| paths.get(&path));
            let end = captures.get(3).map(|m| m.as_str()).unwrap_or("");
            let newline = &captures[4];
            match path {
                Some(path) => format!(
                    "{}# sourceMappingURL=/assets/{path}{end}{newline}",
                    &captures[1]
                ),
                None => format!("{}{end}{newline}", &captures[1]),
            }
        })
        .chars()
        .flat_map(|c| match (c as u32).checked_sub(STRAY_BYTE) {
            // A file that is UTF-8 throughout may hold the character itself.
            Some(byte @ 0x80..=0xFF) if stray => vec![byte as u8],
            _ => c.to_string().into_bytes(),
        })
        .collect()
}

const STRAY_BYTE: u32 = 0x10_0000;

fn readable(bytes: &[u8]) -> String {
    bytes
        .utf8_chunks()
        .flat_map(|chunk| chunk.valid().chars().chain(chunk.invalid().iter().filter_map(|b| char::from_u32(STRAY_BYTE + u32::from(*b)))).collect::<Vec<_>>())
        .collect()
}

fn app_assets<V: Vfs + ?Sized>(vfs: &V, dir: &Path, importmap: bool, tailwind: bool) -> IngestResult<BTreeMap<String, Vec<u8>>> {
    let mut assets = BTreeMap::new();
    for base in ["app/assets", "lib/assets", "vendor/assets"] {
        let base = dir.join(base);
        if !vfs.is_dir(&base) {
            continue;
        }
        let mut roots = vfs.read_dir(&base)?;
        roots.sort();
        for root in roots {
            // What tailwindcss-rails builds from, which it takes off the load path.
            if tailwind && root.ends_with("app/assets/tailwind") {
                continue;
            }
            if vfs.is_dir(&root)
                && !root
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with('.'))
            {
                collect(vfs, &root, &root, &mut assets)?;
            }
        }
    }
    let (configured, initialized) = every_added_path(vfs, dir)?;
    // A folder inside another on the list is not a root of its own (`LoadPath#dedup`, by the text of the path).
    let mut whole: Vec<&str> = if importmap { vec!["app/javascript", "vendor/javascript"] } else { Vec::new() };
    whole.extend(configured.iter().chain(&initialized).filter(|f| f.whole).map(|f| f.dir.as_str()));
    let bare: Vec<&str> = configured.iter().chain(&initialized).filter(|f| !f.whole).map(|f| f.dir.as_str()).collect();
    let is_root = |dir: &str, among: &[&str]| !among.iter().any(|held| *held != dir && dir.starts_with(held));
    let roots = |folders: &[Folder]| folders.iter().filter(|f| f.whole && is_root(&f.dir, &whole)).map(|f| f.dir.clone()).collect::<Vec<_>>();
    // `config/application.rb` runs before importmap-rails' initializer, and the app's initializers after it.
    add_folders(vfs, dir, &roots(&configured), &mut assets)?;
    // importmap-rails' engine adds the app's two JavaScript directories, each a root of its own.
    if importmap {
        for base in ["app/javascript", "vendor/javascript"].into_iter().filter(|base| is_root(base, &whole)) {
            let root = dir.join(base);
            if vfs.is_dir(&root) {
                let mut scripts = BTreeMap::new();
                collect(vfs, &root, &root, &mut scripts)?;
                for (logical, bytes) in scripts {
                    assets.entry(logical).or_insert(bytes);
                }
            }
        }
    }
    add_folders(vfs, dir, &roots(&initialized), &mut assets)?;
    // A mounted engine's directories its own initializer adds to the paths, each a root of its own as Propshaft reads one.
    for root in super::engine_config::asset_dirs() {
        if vfs.is_dir(&root) {
            let mut engine = BTreeMap::new();
            collect(vfs, &root, &root, &mut engine)?;
            // Not over the app's own: its paths come first, so a logical name it has resolves there.
            for (logical, bytes) in engine {
                assets.entry(logical).or_insert(bytes);
            }
        }
    }
    // Last: Propshaft puts what does not start with the app's root, as `"app/components"` does not, behind all that does.
    let bare: Vec<String> = bare.iter().filter(|d| is_root(d, &bare)).map(|d| d.to_string()).collect();
    add_folders(vfs, dir, &bare, &mut assets)?;
    Ok(assets)
}

/// The folders `config/application.rb` adds, and the ones the initializers add.
fn every_added_path<V: Vfs + ?Sized>(vfs: &V, dir: &Path) -> IngestResult<(Vec<Folder>, Vec<Folder>)> {
    let configured = added_paths(vfs, dir, &[dir.join("config/application.rb")])?;
    let initializers = dir.join("config/initializers");
    let initializers = if vfs.is_dir(&initializers) { super::app::read_rb_files(vfs, &initializers)? } else { Vec::new() };
    Ok((configured, added_paths(vfs, dir, &initializers)?))
}

/// The JavaScript under the folders assets are served from, by its path in the app, in the order `Dir[…].sort` gives.
fn script_files<V: Vfs + ?Sized>(vfs: &V, dir: &Path) -> IngestResult<Vec<String>> {
    let (configured, initialized) = every_added_path(vfs, dir)?;
    let mut folders = vec!["app/assets", "lib/assets", "vendor/assets", "app/javascript", "vendor/javascript"];
    folders.extend(configured.iter().chain(&initialized).map(|f| f.dir.as_str()));
    let mut files = Vec::new();
    for root in folders.into_iter().map(|f| dir.join(f)).chain(super::engine_config::asset_dirs()) {
        if vfs.is_dir(&root) {
            super::app::collect_js_tree(vfs, &root, &mut files)?;
        }
    }
    let mut files: Vec<String> = files.iter().filter_map(|f| Some(f.strip_prefix(dir).ok()?.to_str()?.to_string())).collect();
    files.sort();
    files.dedup();
    Ok(files)
}

/// One of `config.assets.paths`, `whole` where it is given from the app's root (`Rails.root.join`).
struct Folder {
    dir: String,
    whole: bool,
}

fn add_folders<V: Vfs + ?Sized>(
    vfs: &V,
    dir: &Path,
    folders: &[String],
    assets: &mut BTreeMap<String, Vec<u8>>,
) -> IngestResult<()> {
    for rel in folders {
        let root = dir.join(rel);
        if !vfs.is_dir(&root) {
            continue;
        }
        let mut added = BTreeMap::new();
        collect(vfs, &root, &root, &mut added)?;
        for (logical, bytes) in added {
            // Not a component's own Ruby and templates, which Rails would serve from here too: the emitted app is no place to publish them.
            let source = Path::new(&logical).extension().and_then(|e| e.to_str()).is_some_and(|e| ["rb", "erb", "haml", "slim", "jbuilder"].contains(&e));
            if !source {
                assets.entry(logical).or_insert(bytes);
            }
        }
    }
    Ok(())
}

/// The folders `files` add to `config.assets.paths`, relative to the app's root and in the order they are added.
fn added_paths<V: Vfs + ?Sized>(vfs: &V, dir: &Path, files: &[PathBuf]) -> IngestResult<Vec<Folder>> {
    struct Added {
        dirs: Vec<Folder>,
        unread: bool,
    }
    impl Added {
        fn take<'pr>(&mut self, values: impl Iterator<Item = Node<'pr>>) {
            for value in values {
                if let Some(list) = value.as_array_node() {
                    self.take(list.elements().iter());
                } else if let Some(folder) = path_of(&value).filter(|f| !f.dir.starts_with('/') && !f.dir.contains("..")) {
                    self.dirs.push(folder);
                } else {
                    self.unread = true;
                }
            }
        }
    }
    impl<'pr> Visit<'pr> for Added {
        fn visit_call_node(&mut self, call: &ruby_prism::CallNode<'pr>) {
            if matches!(constant_id_str(&call.name()), "<<" | "push" | "append" | "concat") && call.receiver().is_some_and(|r| is_assets(&r, "paths")) {
                self.take(call.arguments().iter().flat_map(|a| a.arguments().iter().collect::<Vec<_>>()));
            }
            ruby_prism::visit_call_node(self, call);
        }

        fn visit_call_operator_write_node(&mut self, write: &ruby_prism::CallOperatorWriteNode<'pr>) {
            if constant_id_str(&write.read_name()) == "paths" && write.receiver().is_some_and(|r| is_config_assets(&r)) {
                if constant_id_str(&write.binary_operator()) == "+" {
                    self.take(std::iter::once(write.value()));
                } else {
                    self.unread = true;
                }
            }
            ruby_prism::visit_call_operator_write_node(self, write);
        }
    }
    let mut dirs = Vec::new();
    for file in files.iter().filter(|f| vfs.exists(f)) {
        let bytes = vfs.read(file)?;
        let parsed = super::prism::parse_silent(&bytes);
        let mut added = Added { dirs: Vec::new(), unread: false };
        added.visit(&parsed.node());
        // `node_modules` is a package manager's, and all of it would be written into the emitted app.
        let modules = added.dirs.iter().any(|f| f.dir.starts_with("node_modules") && vfs.is_dir(&dir.join(&f.dir)));
        if added.unread || modules {
            super::survey::continue_or_fail(IngestError::Unsupported {
                file: file.display().to_string(),
                message: "`config.assets.paths` is given a folder that is not written out, or `node_modules`".to_string(),
            })?;
        }
        dirs.extend(added.dirs.into_iter().filter(|f| !f.dir.starts_with("node_modules")));
    }
    Ok(dirs)
}

fn is_assets(node: &Node<'_>, reader: &str) -> bool {
    node.as_call_node().is_some_and(|call| constant_id_str(&call.name()) == reader && call.receiver().is_some_and(|r| is_config_assets(&r)))
}

fn is_config_assets(node: &Node<'_>) -> bool {
    node.as_call_node().is_some_and(|assets| {
        constant_id_str(&assets.name()) == "assets"
            && assets.receiver().and_then(|r| r.as_call_node()).is_some_and(|config| constant_id_str(&config.name()) == "config")
    })
}

/// `Rails.root`, or the `root` an application's own body answers; not an engine's.
fn is_app_root(node: &Node<'_>) -> bool {
    node.as_call_node().is_some_and(|root| {
        constant_id_str(&root.name()) == "root"
            && root.receiver().is_none_or(|owner| {
                super::util::constant_path_of(&owner).is_some_and(|path| path == ["Rails"])
                    || owner.as_call_node().is_some_and(|config| constant_id_str(&config.name()) == "config" && config.receiver().is_none())
            })
    })
}

/// `"app/components"`, `Rails.root.join("app", "components")`, either in a lone interpolation or with `.to_s`.
fn path_of(node: &Node<'_>) -> Option<Folder> {
    if let Some(text) = string_value(node) {
        return Some(Folder { dir: text.trim_end_matches('/').to_string(), whole: false });
    }
    if let Some(text) = node.as_interpolated_string_node() {
        let parts: Vec<Node<'_>> = text.parts().iter().collect();
        let [part] = parts.as_slice() else { return None };
        let inner: Vec<Node<'_>> = part.as_embedded_statements_node()?.statements()?.body().iter().collect();
        let [inner] = inner.as_slice() else { return None };
        return path_of(inner);
    }
    let call = node.as_call_node()?;
    let receiver = call.receiver()?;
    match constant_id_str(&call.name()) {
        "to_s" if call.arguments().is_none() => path_of(&receiver),
        "join" if is_app_root(&receiver) => {
            let parts: Option<Vec<String>> = call.arguments()?.arguments().iter().map(|a| string_value(&a)).collect();
            Some(Folder { dir: parts?.join("/").trim_end_matches('/').to_string(), whole: true })
        }
        _ => None,
    }
}

pub(super) fn version_is_consumed<V: Vfs + ?Sized>(vfs: &V, dir: &Path) -> bool {
    let Some(lock) = vfs.read_to_string(&dir.join("Gemfile.lock")).ok().map(|text| crate::gems::Lockfile::parse(&text))
    else {
        return false;
    };
    lock.has("propshaft")
        && read_version(vfs, dir).is_ok()
        && app_assets(vfs, dir, lock.has("importmap-rails"), lock.has("tailwindcss-rails")).is_ok_and(|assets| !assets.is_empty())
}

/// importmap-rails' `resolve_asset_paths`: each pin's path through Propshaft's `path_to_asset`, a pin whose asset is
/// missing skipped (lobsters pins `to: "./vendor/assets/stylesheets/tom-select.css"`, which no load path holds).
fn digest_pins(pins: &mut Vec<crate::app::ImportmapPin>, paths: &BTreeMap<String, String>) {
    pins.retain_mut(|pin| {
        let Some(rest) = pin.path.strip_prefix("/assets/") else { return true };
        let cut = rest.find(['?', '#']).unwrap_or(rest.len());
        let (logical, suffix) = rest.split_at(cut);
        match paths.get(logical) {
            Some(digested) => {
                pin.path = format!("/assets/{digested}{suffix}");
                true
            }
            // Not every unresolved pin is missing: a gem's own assets (turbo-rails' `turbo.min.js`) are not in this table.
            None => !(pin.of_a_directory || logical.starts_with("./") || logical.starts_with("../")),
        }
    });
}

/// Each `integrity: true` pin's hash, as `Propshaft::Asset#integrity` makes it from the asset as it is served.
fn hash_pins<V: Vfs + ?Sized>(
    vfs: &V,
    dir: &Path,
    pins: &mut [crate::app::ImportmapPin],
    assets: &BTreeMap<String, Vec<u8>>,
    paths: &BTreeMap<String, String>,
) -> IngestResult<()> {
    let algorithm = match integrity_algorithm(vfs, dir) {
        Ok(algorithm) => algorithm,
        Err(error) => {
            super::survey::continue_or_fail(error)?;
            None
        }
    };
    for pin in pins.iter_mut().filter(|p| p.integrity == Integrity::OfAsset) {
        pin.integrity = Integrity::None;
        let (Some(algorithm), Some(logical)) = (algorithm.as_deref(), pin.path.strip_prefix("/assets/")) else { continue };
        match assets.get(logical) {
            Some(bytes) => pin.integrity = Integrity::Hash(integrity(algorithm, &compile(logical, bytes, paths))),
            None if pin.of_a_directory || logical.contains(['?', '#']) => {}
            // A gem's own asset, or one that is missing: which, this table does not tell.
            None => super::survey::continue_or_fail(IngestError::Unsupported {
                file: dir.join("config/importmap.rb").display().to_string(),
                message: format!("import map: the integrity hash of {logical}, which is not one of the app's own assets"),
            })?,
        }
    }
    Ok(())
}

fn integrity(algorithm: &str, bytes: &[u8]) -> String {
    let digest = match algorithm {
        "sha256" => sha2::Sha256::digest(bytes).to_vec(),
        "sha384" => sha2::Sha384::digest(bytes).to_vec(),
        _ => sha2::Sha512::digest(bytes).to_vec(),
    };
    format!("{algorithm}-{}", base64(&digest))
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let bits = (0..3).fold(0u32, |bits, i| bits << 8 | u32::from(chunk.get(i).copied().unwrap_or(0)));
        for i in 0..4 {
            out.push(if i <= chunk.len() { DIGITS[(bits >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// `config.assets.integrity_hash_algorithm`, `None` where the app names none.
fn integrity_algorithm<V: Vfs + ?Sized>(vfs: &V, dir: &Path) -> IngestResult<Option<String>> {
    static SETTING: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"^(?:Rails\.application\.)?config\.assets\.integrity_hash_algorithm\s*=\s*(?:["'](sha256|sha384|sha512)["']|(nil))\s*(?:#.*)?$"#).unwrap()
    });
    let mut algorithm = None;
    let mut files = vec![dir.join("config/application.rb")];
    for (name, everywhere) in [("config/initializers", true), ("config/environments", false)] {
        let folder = dir.join(name);
        if !vfs.is_dir(&folder) {
            continue;
        }
        for file in super::app::read_rb_files(vfs, &folder)? {
            if everywhere {
                files.push(file);
            } else if names_algorithm(vfs, &file).any(|line| !SETTING.captures(line.trim()).is_some_and(|c| c.get(2).is_some())) {
                // One page is written for every environment.
                return Err(unread_algorithm(&file));
            }
        }
    }
    for file in files {
        for line in names_algorithm(vfs, &file) {
            let Some(setting) = SETTING.captures(line.trim()) else { return Err(unread_algorithm(&file)) };
            algorithm = setting.get(1).map(|m| m.as_str().to_string());
        }
    }
    Ok(algorithm)
}

fn names_algorithm<V: Vfs + ?Sized>(vfs: &V, file: &Path) -> impl Iterator<Item = String> + use<V> {
    let text = vfs.read_to_string(file).unwrap_or_default();
    text.lines()
        .filter(|line| line.contains("integrity_hash_algorithm") && !line.trim_start().starts_with('#'))
        .map(str::to_string)
        .collect::<Vec<_>>()
        .into_iter()
}

fn unread_algorithm(file: &Path) -> IngestError {
    IngestError::Unsupported {
        file: file.display().to_string(),
        message: "`config.assets.integrity_hash_algorithm` is read only where it is one of sha256, sha384 and sha512 for every environment".to_string(),
    }
}

/// The logical paths under `app/assets`, less the folder tailwindcss-rails takes off the load path.
fn app_asset_names<V: Vfs + ?Sized>(vfs: &V, dir: &Path, tailwind: bool) -> IngestResult<std::collections::BTreeSet<String>> {
    let base = dir.join("app/assets");
    let mut names = std::collections::BTreeSet::new();
    if !vfs.is_dir(&base) {
        return Ok(names);
    }
    for root in vfs.read_dir(&base)? {
        let name = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if !vfs.is_dir(&root) || name.starts_with('.') || (tailwind && name == "tailwind") {
            continue;
        }
        let mut found = BTreeMap::new();
        collect(vfs, &root, &root, &mut found)?;
        names.extend(found.into_keys());
    }
    Ok(names)
}

fn sheet_names<'a>(assets: impl Iterator<Item = &'a String>) -> Vec<String> {
    // Whole where the name has a dot of its own, which the tag would read as an extension.
    assets.filter_map(|path| path.strip_suffix(".css").map(|stem| if stem.contains('.') { path.clone() } else { stem.to_string() })).collect()
}

fn ruby_string(value: &str) -> String {
    format!("{value:?}").replace('#', "\\#")
}

pub(super) fn ingest<V: Vfs + ?Sized>(
    vfs: &V,
    dir: &Path,
    app: &mut crate::App,
) -> IngestResult<()> {
    if !app
        .gem_lock
        .as_ref()
        .is_some_and(|lock| lock.has("propshaft"))
    {
        return Ok(());
    }
    let version = match read_version(vfs, dir) {
        Ok(version) => version,
        Err(error) => {
            super::survey::continue_or_fail(error)?;
            return Ok(());
        }
    };
    let importmap = app.gem_lock.as_ref().is_some_and(|lock| lock.has("importmap-rails"));
    let tailwind = app.gem_lock.as_ref().is_some_and(|lock| lock.has("tailwindcss-rails"));
    let assets = app_assets(vfs, dir, importmap, tailwind)?;
    let paths = digested_paths(&assets, &version);
    {
        // Not reported here: only what writes an integrity reads it, and `hash_pins` reports for the app's own map.
        let (algorithm, unread) = match integrity_algorithm(vfs, dir) {
            Ok(algorithm) => (algorithm, None),
            Err(error) => (None, Some(error.to_string())),
        };
        let hash = |logical: &str, bytes: &[u8]| algorithm.as_deref().map(|a| integrity(a, &compile(logical, bytes, &paths)));
        app.asset_tables = crate::app::AssetTables {
            files: if importmap { script_files(vfs, dir)? } else { Vec::new() },
            app_sheets: sheet_names(app_asset_names(vfs, dir, tailwind)?.iter()),
            sheets: sheet_names(assets.keys()),
            assets: assets.iter().map(|(logical, bytes)| (logical.clone(), hash(logical, bytes))).collect(),
            unread,
        };
    }
    if let Some(map) = app.importmap.as_mut() {
        if map.pins.iter().any(|p| p.integrity == Integrity::OfAsset) {
            hash_pins(vfs, dir, &mut map.pins, &assets, &paths)?;
        }
        digest_pins(&mut map.pins, &paths);
        // Importmap ingest wrote `importmap_json` from the pins as written, which a CSP hash reads; the page renders the
        // digested pins, so the body is written again from them.
        if let Some(rails) = app.rails_application.as_mut() {
            rails.retain_methods(|m| m.name.as_str() != "importmap_json");
            if let Some(method) = super::app::importmap_json_method(&map.pins)
                && let Ok(mut synth) = crate::runtime_src::parse_methods(&method)
            {
                rails.add_methods(std::mem::take(&mut synth));
            }
        }
    }
    if paths.is_empty() {
        return Ok(());
    }
    // tailwindcss-rails layouts use `stylesheet_link_tag :app`, which Propshaft
    // resolves to the compiled `builds/tailwind.css` logical name.
    let mut lookups = paths.clone();
    if paths.contains_key("tailwind.css") {
        lookups
            .entry("app.css".to_string())
            .or_insert_with(|| paths["tailwind.css"].clone());
    }
    let mut source = "def propshaft_asset_path(source)\ncase source\n".to_string();
    for (logical, path) in &lookups {
        source.push_str(&format!(
            "when {}\n{}\n",
            ruby_string(logical),
            ruby_string(&format!("/assets/{path}"))
        ));
    }
    for (logical, path) in &paths {
        app.binary_assets.push((
            format!("static/assets/{path}"),
            compile(logical, &assets[logical], &paths),
        ));
    }
    source.push_str("else\n\"/assets/#{source}\"\nend\nend\n");
    let mut methods =
        crate::runtime_src::parse_methods(&source).map_err(|message| IngestError::Parse {
            file: "<propshaft_asset_paths>".to_string(),
            message,
        })?;
    let rails = app
        .rails_application
        .get_or_insert_with(crate::ingest::rails_application_class);
    rails.add_methods(std::mem::take(&mut methods));
    Ok(())
}
