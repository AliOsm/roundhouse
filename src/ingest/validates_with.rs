//! `validates_with SomeValidator, max: 5, if: -> { … }, on: :create`
//! (#1348). Rails 8.1.4 builds one `SomeValidator.new(options)` per
//! declaration and calls its `validate(record)` while validating, gated
//! by `if:` / `unless:` / `on:`; the validator adds the record's errors.
//!
//! On the ruby family (`BuildTarget::lowers_validates_with`, whose
//! runtime defines `ActiveModel::Validator`) each declaration becomes
//! model source, ingested like the app's own:
//!
//! ```ruby
//! def __validates_with_article_1
//!   SomeValidator.new(max: 5).validate(self)
//! end
//! validate :__validates_with_article_1, if: -> { … }, on: :create
//! ```
//!
//! so the conditions take `validate`'s existing path. The validator is
//! built on each validation rather than once per declaration, which only
//! a validator keeping state between calls would notice, and its
//! `options` hold the declaration's own keys without the conditions.
//! On Spinel an `ActiveModel::EachValidator` with literal `attributes:`
//! becomes its `validate_each` calls (`ingest::each_validator`), and
//! Rails' own `PresenceValidator` the `validates …, presence:` it stands
//! for: Rails' `validate` reads each attribute by a name Spinel cannot
//! follow. Any other use of either is refused there.
//!
//! Several validator classes in one call, or a condition `validate`
//! does not take (`on: :custom`), keep the declaration the reported gap,
//! as do strict targets.

use crate::app::App;
use crate::dialect::ModelBodyItem;
use crate::expr::ExprNode;
use crate::ingest::prism_api::PrismLocation;

const PRESENCE: &str = "ActiveModel::Validations::PresenceValidator";

/// Expand every reproducible `validates_with` in a model body, in place,
/// and mark the runtime as defining `ActiveModel::Validator`.
pub(crate) fn expand(app: &mut App, target: crate::build_target::BuildTarget) -> Vec<crate::diagnostic::Diagnostic> {
    app.ports_active_model_validator = true;
    let mut diagnostics = Vec::new();
    let sources = app.sources.clone();
    let guards = app.validates_with_guards.clone();
    let library_classes: Vec<(String, Option<String>, Vec<String>, bool)> = if target == crate::build_target::BuildTarget::Spinel {
        app.library_classes
            .iter()
            .map(|c| {
                let name = c.name.0.as_str().trim_start_matches("::").to_string();
                let parent = c.parent.as_ref().map(|p| p.0.as_str().trim_start_matches("::").to_string());
                let includes = c.includes().map(|i| i.0.as_str().trim_start_matches("::").to_string()).collect();
                let has_validate = c.methods().any(|m| m.receiver == crate::dialect::MethodReceiver::Instance && m.name.as_str() == "validate");
                (name, parent, includes, has_validate)
            })
            .collect()
    } else {
        Vec::new()
    };
    let each = super::each_validator::by_validate_each(app);
    // One count for the app, not per model: a parent model's method must
    // not share a name with its subclass's, which would override it, and
    // owners can underscore alike (`Foo_Bar`, `Foo::Bar`). The owner in
    // the name is only for reading.
    let mut counter = 0usize;
    for model in &mut app.models {
        let owner = crate::naming::underscore_words(model.name.0.as_str());
        let mut body = Vec::with_capacity(model.body.len());
        for item in std::mem::take(&mut model.body) {
            if target == crate::build_target::BuildTarget::Spinel
                && let ModelBodyItem::Unknown { expr, .. } = &item
                && let ExprNode::Send { recv: None, method, .. } = &*expr.node
                && method.as_str() == "validates_with"
                && let Some(text) = source_text(&sources, expr.span)
                && let Some(class_name) = validator_class_name(text)
            {
                let trimmed = class_name.trim_start_matches("::");
                let guard = guards.iter().find(|g| (g.file, g.start) == (expr.span.file.0, expr.span.start)).map(|g| format!("if: -> {{ is_a?({}) }}", g.class));
                if let Some((items, warnings)) = each_source(text, &each, &format!("{owner}_with"), &mut counter, guard.as_deref())
                    .and_then(|src| ingest_source_with_constants(&src, &model.name, &constants_at(&sources, expr.span)))
                {
                    diagnostics.extend(warnings.into_iter().map(|mut diagnostic| {
                        diagnostic.span = expr.span;
                        diagnostic
                    }));
                    body.extend(items);
                    continue;
                }
                if trimmed == PRESENCE {
                    diagnostics.push(crate::diagnostic::Diagnostic::unsupported(
                        expr.span,
                        Some(crate::ident::Symbol::from("spinel")),
                        "ruby_family_runtime_constant",
                        "ActiveModel::Validations::PresenceValidator is not available as a class/module value on spinel",
                    ));
                    continue;
                }
                if is_spinel_unimplemented_each_validator(trimmed, model.name.0.as_str(), &library_classes) {
                    diagnostics.push(crate::diagnostic::Diagnostic::unsupported(
                        expr.span,
                        Some(crate::ident::Symbol::from("spinel")),
                        "validates_with",
                        format!(
                            "`validates_with {class_name}` in `{}` uses an ActiveModel::EachValidator subclass without its own `validate`, which runs only on Ruby/JRuby",
                            model.name.0.as_str()
                        ),
                    ));
                    continue;
                }
            }
            let expanded = match &item {
                ModelBodyItem::Unknown { expr, .. } => match &*expr.node {
                    ExprNode::Send { recv: None, method, .. } if method.as_str() == "validates_with" => {
                        let text = source_text(&sources, expr.span);
                        // An STI subclass's, moved here: run for it only.
                        let guard = guards.iter().find(|g| (g.file, g.start) == (expr.span.file.0, expr.span.start)).map(|g| &g.class).map(|class| format!("if: -> {{ is_a?({class}) }}"));
                        text.and_then(|t| {
                            counter += 1;
                            let name = format!("__validates_with_{owner}_{counter}");
                            generated_source(t, &name, guard.as_deref())
                                .and_then(|src| ingest_source_with_constants(&src, &model.name, &constants_at(&sources, expr.span)))
                        })
                    }
                    _ => None,
                },
                _ => None,
            };
            match expanded {
                Some((items, warnings)) => {
                    diagnostics.extend(warnings.into_iter().map(|mut diagnostic| {
                        diagnostic.span = item.span();
                        diagnostic
                    }));
                    body.extend(items);
                }
                None => body.push(item),
            }
        }
        model.body = body;
    }
    diagnostics
}

fn validator_class_name(call_text: &str) -> Option<String> {
    let result = ruby_prism::parse(call_text.as_bytes());
    let root = result.node();
    let call = root.as_program_node()?.statements().body().iter().next()?.as_call_node()?;
    let first = call.arguments()?.arguments().iter().next()?;
    if first.as_constant_read_node().is_none() && first.as_constant_path_node().is_none() {
        return None;
    }
    let loc = first.location();
    call_text.get(loc.start_offset()..loc.end_offset()).map(str::to_string)
}

fn is_spinel_unimplemented_each_validator(
    written: &str,
    model_name: &str,
    classes: &[(String, Option<String>, Vec<String>, bool)],
) -> bool {
    let mut candidates = Vec::new();
    let mut scope = model_name;
    while !scope.is_empty() {
        candidates.push(format!("{scope}::{written}"));
        scope = scope.rsplit_once("::").map_or("", |(prefix, _)| prefix);
    }
    candidates.push(written.to_string());
    let Some(start) = candidates.into_iter().find(|cand| classes.iter().any(|(n, ..)| n == cand)) else {
        return false;
    };
    let mut seen: crate::det::HashSet<String> = Default::default();
    let mut cur = Some(start);
    let mut reaches_each_validator = false;
    let mut defines_validate = false;
    while let Some(name) = cur {
        if !seen.insert(name.clone()) {
            break;
        }
        if matches!(name.as_str(), "ActiveModel::EachValidator" | "ActiveModel::Validations::PresenceValidator") {
            reaches_each_validator = true;
            break;
        }
        let matching: Vec<_> = classes.iter().filter(|(n, ..)| n == &name).collect();
        if matching.iter().any(|(_, _, _, has_v)| *has_v) {
            defines_validate = true;
        }
        let mut inc_queue: Vec<String> = matching.iter().flat_map(|(_, _, incs, _)| incs.iter().cloned()).collect();
        let mut inc_seen: crate::det::HashSet<String> = Default::default();
        while let Some(inc) = inc_queue.pop() {
            if !inc_seen.insert(inc.clone()) {
                continue;
            }
            for (_, _, sub_incs, has_v) in classes.iter().filter(|(n, ..)| n == &inc) {
                if *has_v {
                    defines_validate = true;
                }
                inc_queue.extend(sub_incs.iter().cloned());
            }
        }
        cur = matching.iter().find_map(|(_, parent, ..)| parent.clone());
    }
    reaches_each_validator && !defines_validate
}

/// The source for a declaration with literal `attributes:` of `PresenceValidator` or one of `each`, or None.
fn each_source(call_text: &str, each: &[String], owner: &str, counter: &mut usize, guard: Option<&str>) -> Option<String> {
    let class = validator_class_name(call_text)?.trim_start_matches("::").to_string();
    if class != PRESENCE && !each.contains(&class) {
        return None;
    }
    let result = ruby_prism::parse(call_text.as_bytes());
    let root = result.node();
    let call = root.as_program_node()?.statements().body().iter().next()?.as_call_node()?;
    let args: Vec<_> = call.arguments()?.arguments().iter().collect();
    let [_, options] = args.as_slice() else { return None };
    let mut attrs = Vec::new();
    let (mut own, mut shared) = (Vec::new(), Vec::new());
    for el in options.as_keyword_hash_node()?.elements().iter() {
        let assoc = el.as_assoc_node()?;
        let key = String::from_utf8_lossy(assoc.key().as_symbol_node()?.unescaped()).into_owned();
        let text = String::from_utf8_lossy(assoc.location().as_slice()).into_owned();
        match key.as_str() {
            "attributes" => {
                let value = assoc.value();
                let names: Vec<ruby_prism::Node<'_>> = match value.as_array_node() {
                    Some(array) => array.elements().iter().collect(),
                    None => vec![value],
                };
                for name in &names {
                    attrs.push(format!(":{}", super::util::symbol_or_string_value(name).filter(|n| super::each_validator::plain_reader(n))?));
                }
            }
            "if" | "unless" | "on" | "allow_nil" | "allow_blank" | "strict" => shared.push(text),
            // `validates …, presence:` has nowhere to put it.
            "prepend" if class == PRESENCE => return None,
            _ => own.push(text),
        }
    }
    if attrs.is_empty() {
        return None;
    }
    let attrs = attrs.join(", ");
    if class == PRESENCE {
        shared.extend(guard.map(str::to_string));
        let rule = if own.is_empty() { "true".to_string() } else { format!("{{ {} }}", own.join(", ")) };
        let options = std::iter::once(format!("presence: {rule}")).chain(shared).collect::<Vec<_>>().join(", ");
        return Some(format!("class GeneratedValidatesWith\n  validates {attrs}, {options}\nend\n"));
    }
    own.extend(shared);
    own.extend(guard.map(str::to_string));
    super::each_validator::source_of(&format!("validates {attrs}, __with: {{ {} }}", own.join(", ")), &class, owner, counter)
}

fn is_declaration(expr: &crate::expr::Expr) -> bool {
    matches!(&*expr.node, ExprNode::Send { recv: None, method, .. } if method.as_str() == "validates_with")
}

/// Whether [`expand`] takes `expr`, a statement of `model`'s body.
pub(crate) fn expands(app: &App, model: &crate::dialect::Model, expr: &crate::expr::Expr) -> bool {
    is_declaration(expr)
        && source_text(&app.sources, expr.span)
            .and_then(|text| generated_source(text, "__validates_with", None))
            .is_some_and(|src| ingest_source_with_constants(&src, &model.name, &constants_at(&app.sources, expr.span)).is_some())
}

/// One error per declaration [`expand`] would take, on a target that does not expand it: nothing else reports it there.
pub(crate) fn refuse(app: &App, target: &str) -> Vec<crate::diagnostic::Diagnostic> {
    let mut out = Vec::new();
    for model in &app.models {
        for item in &model.body {
            let ModelBodyItem::Unknown { expr, .. } = item else { continue };
            if expands(app, model, expr) {
                out.push(crate::diagnostic::Diagnostic::unsupported(
                    expr.span,
                    Some(crate::ident::Symbol::from(target)),
                    "validates_with",
                    format!("`validates_with` in `{}` runs only on the Ruby family, so it would be dropped from the output", model.name.0.as_str()),
                ));
            }
        }
    }
    out
}

fn source_text(sources: &[crate::span::SourceFile], span: crate::span::Span) -> Option<&str> {
    let file = sources.get((span.file.0 as usize).checked_sub(1)?)?;
    file.text.get(span.start as usize..span.end as usize)
}

/// The model source for one `validates_with` call's text, or None when
/// it isn't one validator class with keyword options. `guard` is one more
/// condition (`if: -> { is_a?(Sub) }`).
fn generated_source(call_text: &str, name: &str, guard: Option<&str>) -> Option<String> {
    let result = ruby_prism::parse(call_text.as_bytes());
    let root = result.node();
    let call = root.as_program_node()?.statements().body().iter().next()?.as_call_node()?;
    let args: Vec<_> = call.arguments()?.arguments().iter().collect();
    let slice = |loc: ruby_prism::Location<'_>| -> Option<String> {
        call_text.get(loc.start_offset()..loc.end_offset()).map(str::to_string)
    };
    let (class, rest) = args.split_first()?;
    if class.as_constant_read_node().is_none() && class.as_constant_path_node().is_none() {
        return None;
    }
    let class = slice(class.location())?;
    let mut own = Vec::new();
    let mut conditions = Vec::new();
    match rest {
        [] => {}
        [options] => {
            let hash = options.as_keyword_hash_node()?;
            for el in hash.elements().iter() {
                let assoc = el.as_assoc_node()?;
                let key = assoc.key().as_symbol_node()?;
                let key_name = String::from_utf8_lossy(key.unescaped()).into_owned();
                let text = slice(assoc.location())?;
                // Scheduling also remains visible in the validator's options.
                if key_name == "prepend" {
                    own.push(text.clone());
                }
                if matches!(key_name.as_str(), "if" | "unless" | "on" | "prepend") {
                    conditions.push(text);
                } else {
                    own.push(text);
                }
            }
        }
        _ => return None,
    }
    let built = if own.is_empty() { format!("{class}.new") } else { format!("{class}.new({})", own.join(", ")) };
    conditions.extend(guard.map(str::to_string));
    let validate = std::iter::once(format!(":{name}")).chain(conditions).collect::<Vec<_>>().join(", ");
    Some(format!(
        "class GeneratedValidatesWith\n  def {name}\n    {built}.validate(self)\n  end\n\n  validate {validate}\nend\n"
    ))
}

/// The body items of `src`'s one class, ingested as model source under
/// its own isolated scope (as `delegate` forwarders are). None when it
/// doesn't ingest cleanly, or `validate` doesn't take its conditions.
pub(super) fn ingest_source(src: &str, owner: &crate::ident::ClassId) -> Option<Vec<ModelBodyItem>> {
    ingest_source_with_constants(src, owner, &Default::default())
        .and_then(|(items, warnings)| warnings.is_empty().then_some(items))
}

pub(super) fn ingest_source_with_constants(src: &str, owner: &crate::ident::ClassId, constants: &super::model::ClassConsts) -> Option<(Vec<ModelBodyItem>, Vec<crate::diagnostic::Diagnostic>)> {
    let (items, diags) = crate::ingest::prism::scope(|| -> Option<Vec<ModelBodyItem>> {
        let result = crate::ingest::prism::parse(src.as_bytes(), "<validates_with>");
        let root = result.node();
        let class = root.as_program_node()?.statements().body().iter().next()?.as_class_node()?;
        let body = class.body()?;
        let mut out = Vec::new();
        for stmt in super::util::flatten_statements(body) {
            out.extend(
                super::model::ingest_model_body_items(&stmt, owner, "<validates_with>", Vec::new(), None, constants)
                    .ok()?,
            );
        }
        Some(out)
    });
    // An unknown scheduling value keeps the callback in ordinary order.
    // Other ingest diagnostics still decline the generated declaration.
    if diags.iter().any(|diagnostic| diagnostic.severity != crate::diagnostic::Severity::Warning
        || !matches!(&diagnostic.kind, crate::diagnostic::DiagnosticKind::IgnoredValidatorOption { validator, option, .. }
            if validator.as_str() == "validate" && option.as_str() == "prepend")) {
        return None;
    }
    let items = items?;
    // `validate` declined its conditions: it stayed an Unknown.
    if items.iter().any(|i| matches!(i, ModelBodyItem::Unknown { .. })) {
        return None;
    }
    Some((items, diags))
}

/// Generated callbacks read scheduling constants in the original declaration's
/// body. The constructor source stays unchanged, retaining options[:prepend].
pub(super) fn constants_at(sources: &[crate::span::SourceFile], span: crate::span::Span) -> super::model::ClassConsts {
    let Some(source) = (span.file.0 as usize).checked_sub(1).and_then(|i| sources.get(i)) else { return Default::default() };
    let parsed = super::prism::parse_silent(source.text.as_bytes());
    let root = parsed.node();
    let classes = super::util::find_all_classes_with_scope(&root).into_iter().map(|(_, c)| (c.location(), c.body()));
    let modules = super::util::find_all_module_declarations_with_scope(&root).into_iter().map(|(_, m)| (m.location(), m.body()));
    classes.chain(modules)
        .filter(|(loc, _)| loc.start_offset() <= span.start as usize && (span.start as usize) < loc.end_offset())
        .max_by_key(|(loc, _)| loc.start_offset())
        .and_then(|(_, body)| body)
        .map(|body| super::model::ClassConsts::collect(&super::util::flatten_statements(body), &source.path))
        .unwrap_or_default()
}
