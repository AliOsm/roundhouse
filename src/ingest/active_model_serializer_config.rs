//! Not read as a default: active_model_serializers sends each use naming no `adapter:` through `config.adapter`.

use super::util::{constant_id_str, constant_path_of, symbol_value};
use crate::ingest::prism_api::PrismLocation;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Adapter {
    #[default]
    Attributes,
    Json,
}

impl Adapter {
    pub(super) fn named(name: &str) -> Option<Self> {
        match name {
            "attributes" => Some(Self::Attributes),
            "json" => Some(Self::Json),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Configured {
    Read(Adapter),
    Unread(String),
}

#[derive(Default)]
pub(super) struct Config {
    adapter: Vec<Setting<Adapter>>,
    key_transform: Vec<Setting<()>>,
}

struct Setting<T> {
    value: Option<T>,
    always: bool,
    at: String,
}

impl Config {
    pub(super) fn read<'a>(files: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut config = Self::default();
        for (path, text) in files {
            if !mentions_gem(text) {
                continue;
            }
            let parsed = super::prism::parse_silent(text.as_bytes());
            let mut visit = Settings { config: &mut config, path, text, branches: usize::from(path.contains("config/environments/")) };
            ruby_prism::Visit::visit(&mut visit, &parsed.node());
        }
        config
    }

    pub(super) fn adapter(&self) -> Configured {
        match settled(&self.adapter) {
            Ok(adapter) => Configured::Read(adapter),
            Err(at) => Configured::Unread(at),
        }
    }

    pub(super) fn transforms_keys(&self) -> Option<String> {
        settled(&self.key_transform).err()
    }
}

fn settled<T: Copy + Default + PartialEq>(settings: &[Setting<T>]) -> Result<T, String> {
    let last = settings.iter().rev().find(|s| s.always);
    if let Some(Setting { value: None, at, .. }) = last {
        return Err(at.clone());
    }
    let value = last.and_then(|s| s.value).unwrap_or_default();
    match settings.iter().find(|s| !s.always && s.value != Some(value)) {
        Some(s) => Err(s.at.clone()),
        None => Ok(value),
    }
}

pub(super) fn reads_statement(text: &str) -> bool {
    let config = Config::read([("", text)]);
    let settings = config.adapter.len() + config.key_transform.len();
    settings == 1 && matches!(config.adapter(), Configured::Read(_)) && config.transforms_keys().is_none()
        && config.adapter.iter().map(|s| s.always).chain(config.key_transform.iter().map(|s| s.always)).all(|always| always)
}

fn mentions_gem(text: &str) -> bool {
    text.contains("ActiveModelSerializers") || text.contains("ActiveModel::Serializer")
}

struct Settings<'a> {
    config: &'a mut Config,
    path: &'a str,
    text: &'a str,
    branches: usize,
}

impl Settings<'_> {
    fn set(&mut self, key: &str, value: Option<&ruby_prism::Node<'_>>, offset: usize) {
        let line = 1 + self.text.as_bytes()[..offset].iter().filter(|b| **b == b'\n').count();
        let at = format!("{}:{line}", self.path);
        let always = self.branches == 0;
        match key {
            "adapter" => {
                let value = value.and_then(adapter_value);
                self.config.adapter.push(Setting { value, always, at });
            }
            "key_transform" => {
                let unchanged = value.is_some_and(|v| v.as_nil_node().is_some() || literal_name(v).as_deref() == Some("unaltered"));
                self.config.key_transform.push(Setting { value: unchanged.then_some(()), always, at });
            }
            _ => {}
        }
    }

    fn branch(&mut self, visit: impl FnOnce(&mut Self)) {
        self.branches += 1;
        visit(self);
        self.branches -= 1;
    }
}

fn literal_name(node: &ruby_prism::Node<'_>) -> Option<String> {
    symbol_value(node).or_else(|| node.as_string_node().map(|s| String::from_utf8_lossy(s.unescaped()).into_owned()))
}

fn adapter_value(node: &ruby_prism::Node<'_>) -> Option<Adapter> {
    if let Some(path) = constant_path_of(node) {
        return match path.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            ["ActiveModelSerializers", "Adapter", "Attributes"] => Some(Adapter::Attributes),
            ["ActiveModelSerializers", "Adapter", "Json"] => Some(Adapter::Json),
            _ => None,
        };
    }
    Adapter::named(&literal_name(node)?)
}

fn is_config(node: &ruby_prism::Node<'_>) -> bool {
    if node.as_local_variable_read_node().is_some() {
        return true;
    }
    let Some(call) = node.as_call_node() else { return false };
    let on_gem = call.receiver().and_then(|r| constant_path_of(&r)).is_some_and(|path| {
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        path == ["ActiveModelSerializers"] || path == ["ActiveModel", "Serializer"]
    });
    on_gem && constant_id_str(&call.name()) == "config"
}

impl<'pr> ruby_prism::Visit<'pr> for Settings<'_> {
    fn visit_call_node(&mut self, node: &ruby_prism::CallNode<'pr>) {
        if node.receiver().is_some_and(|r| is_config(&r)) {
            let args: Vec<_> = node.arguments().map(|a| a.arguments().iter().collect()).unwrap_or_default();
            let offset = node.location().start_offset();
            match (constant_id_str(&node.name()), args.as_slice()) {
                ("adapter=", [value]) => self.set("adapter", Some(value), offset),
                ("key_transform=", [value]) => self.set("key_transform", Some(value), offset),
                ("[]=", [key, value]) => {
                    if let Some(key) = symbol_value(key) {
                        self.set(&key, Some(value), offset);
                    }
                }
                _ => {}
            }
        }
        ruby_prism::visit_call_node(self, node);
    }
    fn visit_call_or_write_node(&mut self, node: &ruby_prism::CallOrWriteNode<'pr>) {
        if node.receiver().is_some_and(|r| is_config(&r)) {
            self.set(constant_id_str(&node.read_name()), None, node.location().start_offset());
        }
    }
    fn visit_if_node(&mut self, node: &ruby_prism::IfNode<'pr>) {
        self.branch(|v| ruby_prism::visit_if_node(v, node));
    }
    fn visit_unless_node(&mut self, node: &ruby_prism::UnlessNode<'pr>) {
        self.branch(|v| ruby_prism::visit_unless_node(v, node));
    }
    fn visit_case_node(&mut self, node: &ruby_prism::CaseNode<'pr>) {
        self.branch(|v| ruby_prism::visit_case_node(v, node));
    }
    fn visit_and_node(&mut self, node: &ruby_prism::AndNode<'pr>) {
        self.branch(|v| ruby_prism::visit_and_node(v, node));
    }
    fn visit_or_node(&mut self, node: &ruby_prism::OrNode<'pr>) {
        self.branch(|v| ruby_prism::visit_or_node(v, node));
    }
    fn visit_rescue_node(&mut self, node: &ruby_prism::RescueNode<'pr>) {
        self.branch(|v| ruby_prism::visit_rescue_node(v, node));
    }
    fn visit_def_node(&mut self, node: &ruby_prism::DefNode<'pr>) {
        self.branch(|v| ruby_prism::visit_def_node(v, node));
    }
}
