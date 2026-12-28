//! Fixture YAML values with last-key-wins maps and fresh anchor identities.
//! Parse structure before resolving aliases: text inside scalars is never syntax.

use crate::det::HashMap;

use serde_yaml_ng::{Mapping, Value};
use yaml_rust2::parser::{Event, Parser, Tag};
use yaml_rust2::scanner::TScalarStyle;

pub(super) fn parse(source: &str) -> Result<Value, String> {
    read(source, plain_scalar)
}

/// [`parse`], but with a plain scalar as Psych reads it: `yes` is true, and one it reads as another number, a date or a
/// Symbol (`012`, `10:30`, `1e3`, `:a`) is tagged [`READ_BY_PSYCH`].
pub(super) fn parse_as_psych(source: &str) -> Result<Value, String> {
    read(source, psych_scalar)
}

pub(super) const READ_BY_PSYCH: &str = "roundhouse/read-by-psych";

fn read(source: &str, plain: fn(String) -> Value) -> Result<Value, String> {
    let mut reader = Reader {
        parser: Parser::new_from_str(source),
        anchors: HashMap::default(),
        plain,
    };
    reader.expect(Event::StreamStart)?;
    match reader.next()? {
        Event::StreamEnd => return Ok(Value::Null),
        Event::DocumentStart => {}
        other => return Err(format!("expected document start, got {other:?}")),
    }
    let value = reader.value(None, 0)?;
    reader.expect(Event::DocumentEnd)?;
    reader.expect(Event::StreamEnd)?;
    Ok(value)
}

struct Reader<'a> {
    parser: Parser<std::str::Chars<'a>>,
    anchors: HashMap<usize, Value>,
    plain: fn(String) -> Value,
}

impl Reader<'_> {
    fn next(&mut self) -> Result<Event, String> {
        self.parser
            .next_token()
            .map(|(event, _)| event)
            .map_err(|e| e.to_string())
    }

    fn expect(&mut self, expected: Event) -> Result<(), String> {
        let actual = self.next()?;
        if actual == expected {
            Ok(())
        } else {
            Err(format!("expected {expected:?}, got {actual:?}"))
        }
    }

    fn value(&mut self, merge_owner: Option<usize>, depth: usize) -> Result<Value, String> {
        if depth > 128 {
            return Err("fixture YAML nesting limit exceeded".to_string());
        }
        let (value, anchor) = match self.next()? {
            Event::Scalar(text, style, anchor, tag) => {
                let value = if let Some(tag) = tag {
                    // Let the existing scalar resolver retain its tag and number
                    // semantics; JSON string escaping is also valid YAML quoting.
                    let quoted = serde_json::to_string(&text).map_err(|e| e.to_string())?;
                    serde_yaml_ng::from_str(&format!("!<{}{}> {quoted}", tag.handle, tag.suffix))
                        .map_err(|e| e.to_string())?
                } else if style == TScalarStyle::Plain {
                    (self.plain)(text)
                } else {
                    Value::String(text)
                };
                (value, anchor)
            }
            Event::MappingStart(anchor, tag) => {
                let mut map = Mapping::new();
                while self.parser.peek().map_err(|e| e.to_string())?.0 != Event::MappingEnd {
                    let key = self.value(None, depth + 1)?;
                    let owner = (anchor != 0 && key.as_str() == Some("<<")).then_some(anchor);
                    let value = self.value(owner, depth + 1)?;
                    map.insert(key, value);
                }
                self.expect(Event::MappingEnd)?;
                (tagged(Value::Mapping(map), tag), anchor)
            }
            Event::SequenceStart(anchor, tag) => {
                let mut sequence = Vec::new();
                while self.parser.peek().map_err(|e| e.to_string())?.0 != Event::SequenceEnd {
                    sequence.push(self.value(merge_owner, depth + 1)?);
                }
                self.expect(Event::SequenceEnd)?;
                (tagged(Value::Sequence(sequence), tag), anchor)
            }
            Event::Alias(id) => {
                if merge_owner == Some(id) {
                    // Merging a mapping into itself adds no keys. Other cycles
                    // cannot be represented as fixture values, so reject them.
                    return Ok(Value::Mapping(Mapping::new()));
                }
                return self.anchors.get(&id).cloned().ok_or_else(|| {
                    "recursive fixture YAML alias outside a self-merge".to_string()
                });
            }
            other => return Err(format!("expected fixture value, got {other:?}")),
        };
        if anchor != 0 {
            self.anchors.insert(anchor, value.clone());
        }
        Ok(value)
    }
}

fn plain_scalar(text: String) -> Value {
    // Resolve scalar types without parsing another YAML document: `---` and
    // `...` can be ordinary mapping values, and must remain strings here.
    match text.as_str() {
        "" | "~" | "null" | "Null" | "NULL" => Value::Null,
        "true" | "True" | "TRUE" => Value::Bool(true),
        "false" | "False" | "FALSE" => Value::Bool(false),
        _ => text
            .parse::<serde_yaml_ng::Number>()
            .map(Value::Number)
            .unwrap_or(Value::String(text)),
    }
}

fn psych_scalar(text: String) -> Value {
    use std::sync::LazyLock;
    static SAME: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\A[-+]?(0|[1-9][0-9]*)(\.[0-9]+)?\z").unwrap());
    static OTHER: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?x)\A(?: :. | [-+]?[0-9][0-9_,]*(?:\.[0-9_,]*)?(?:[eE][-+]?[0-9]+)?\z | [-+]?\.[0-9] | [-+]?\.(?i:inf|nan)\z
            | [-+]?0[xob][0-9a-fA-F_,]+\z | [-+]?[0-9][0-9_]*(?::[0-5]?[0-9])+(?:\.[0-9_]*)?\z
            | [0-9]{4}-[0-9]{1,2}-[0-9]{1,2}(?:[Tt\s]|\z) )",
        )
        .unwrap()
    });
    match text.to_ascii_lowercase().as_str() {
        "yes" | "on" | "true" => return Value::Bool(true),
        "no" | "off" | "false" => return Value::Bool(false),
        _ => {}
    }
    let whole = !text.contains('.');
    let value = plain_scalar(text.clone());
    let differs = match &value {
        Value::Number(n) => !SAME.is_match(&text) || (whole && n.is_f64()),
        Value::String(_) => OTHER.is_match(&text),
        _ => false,
    };
    if !differs {
        return value;
    }
    Value::Tagged(Box::new(serde_yaml_ng::value::TaggedValue {
        tag: serde_yaml_ng::value::Tag::new(READ_BY_PSYCH),
        value: Value::String(text),
    }))
}

fn tagged(value: Value, tag: Option<Tag>) -> Value {
    match tag {
        None => value,
        Some(tag) if tag.handle == "tag:yaml.org,2002:" => value,
        Some(tag) => Value::Tagged(Box::new(serde_yaml_ng::value::TaggedValue {
            tag: serde_yaml_ng::value::Tag::new(format!("{}{}", tag.handle, tag.suffix)),
            value,
        })),
    }
}
