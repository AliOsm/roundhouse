//! HAML template compiler (Mastodon subset — see roundhouse#59).
//!
//! Like [`crate::erb`], this compiles a template to the `_buf`-append Ruby
//! shape (`_buf = ""` … `_buf = _buf + EXPR` … `_buf`) plus a segment map,
//! so the result flows through the shared `ingest_template` view pipeline
//! unchanged. The difference from ERB is structural: HAML is
//! indentation-nested with no explicit `<% end %>`, so the compiler walks
//! lines against an **indentation stack** of open frames, each of which
//! knows how to close when the indentation drops (an element emits its
//! `</tag>`, a Ruby block emits `end`, an output block emits `end).to_s`).
//!
//! Scope is the disciplined subset Mastodon actually uses: `%tag`,
//! `.class`/`#id` shortcuts, `{…}` Ruby-hash attributes (via the runtime
//! `render_attrs` helper), `=`/`-` output & silent code (incl. `… do |x|`
//! blocks and `if/else` middle markers), `#{}` text interpolation, the
//! `:ruby` / `:javascript` / `:css` / `:plain` filters, `(…)` html attrs,
//! multiline `|`, doctypes, and `-#` / `/` comments. Object refs and the
//! other filters are recorded as a survey gap rather than mis-compiled.
//! Whitespace-removal `<`/`>` is parsed but not yet semantically applied
//! (a byte-identical conformance follow-on).

use crate::erb::{ErbSegment, interpolation_end, is_block_expr, is_unescaped_call, opens_passthrough_block, ruby_string_literal};

/// HTML void elements: rendered without a close tag and never opening a
/// child frame.
pub(crate) const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Byte width of `s`'s leading ASCII/Unicode whitespace — the amount
/// `trim()`/`trim_start()` strips off the front. Callers that pass a
/// post-trim expression to a span-mapped helper (`output`/`silent`) add
/// this to the pre-trim `e_start` so the mapped range starts at the
/// expression's real first byte rather than at the marker (`=`/`-`/…)
/// itself — otherwise `=  expr` (2+ spaces after the marker) maps every
/// offset too early by the stripped width (roundhouse#1048).
fn leading_ws_len(s: &str) -> usize {
    s.len() - s.trim_start().len()
}

/// Ruby control-flow continuations: at the same indent as their opener,
/// they continue the block (emit inline, keep the frame) rather than
/// closing it.
pub(crate) fn is_middle_marker(code: &str) -> bool {
    let head = code.trim_start();
    for kw in ["else", "elsif", "when", "in", "rescue", "ensure"] {
        if head == kw || head.starts_with(&format!("{kw} ")) {
            return true;
        }
    }
    false
}

/// How an open frame closes when the indentation drops below it.
pub(crate) enum Close {
    /// An HTML element — emit `</tag>` as buffer text.
    Tag(String),
    /// A Ruby control block (`- if`, `- each do`, …) — emit `end`.
    RubyEnd,
    /// An output block (`= form_with … do |f|`) — emit `end).to_s`.
    OutputEnd,
    /// Arbitrary trailing text (HTML-comment `-->`).
    Text(String),
    /// Nothing (`-#` skip, `:ruby` / unsupported-filter capture).
    Nothing,
}

/// How child lines (more indented than this frame) are handled.
#[derive(PartialEq)]
pub(crate) enum Capture {
    /// Normal HAML nesting.
    None,
    /// `:ruby` filter — children are raw Ruby statements.
    RawRuby,
    /// `-#` comment / unsupported filter — children are dropped.
    Skip,
}

pub(crate) struct Frame {
    pub(crate) indent: usize,
    pub(crate) close: Close,
    pub(crate) capture: Capture,
    /// Ruby control block — eligible to be continued by an `else`/`when`/…
    /// middle marker at the same indent.
    pub(crate) ruby_block: bool,
}

/// Compile HAML source to the `_buf`-append Ruby program.
pub fn compile_haml(source: &str) -> String {
    compile_haml_mapped(source).0
}

/// As [`compile_haml`], plus the compiled-Ruby ↔ template segment map
/// (see [`ErbSegment`]) the view pipeline uses to translate spans back to
/// template coordinates.
pub fn compile_haml_mapped(source: &str) -> (String, Vec<ErbSegment>) {
    let mut c = Compiler {
        out: String::new(),
        map: Vec::new(),
        stack: Vec::new(),
    };
    c.out.push_str("_buf = \"\"\n");

    let lines = split_lines(source);
    let unit = lines.iter().map(|(_, l)| leading_ws_len(l)).zip(&lines).find(|(n, (_, l))| *n > 0 && *n < l.len()).map_or(2, |(n, _)| n);
    let mut adopters = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let at = i;
        let (line_start, line) = lines[i];
        i += 1;
        let indent = line.len() - line.trim_start().len();
        let content = line.trim_start();
        if content.is_empty() {
            continue;
        }

        // Inside a `-#` comment, deeper lines are dropped without HAML parsing.
        if c.stack.last().is_some_and(|top| top.capture != Capture::None && indent > top.indent) {
            continue;
        }

        if let Some(name) = content.strip_prefix(':') {
            c.close_to(indent, false);
            let end = lines[i..].iter().position(|(_, l)| !l.trim().is_empty() && leading_ws_len(l) <= indent).map_or(lines.len(), |n| i + n);
            c.filter(name.trim(), &lines[i..end], indent + unit);
            i = end;
            continue;
        }

        let mut content = content.to_string();
        let mut joined = false;
        // `a, |` over several lines, each ending in the bar.
        if is_piped(&content) {
            content.truncate(content.trim_end().len() - 1);
            while let Some((_, next)) = lines.get(i) {
                let next = next.trim();
                if !next.is_empty() && !is_piped(next) {
                    break;
                }
                content.push_str(next.strip_suffix('|').unwrap_or(next));
                joined = true;
                i += 1;
            }
        }
        // A tag's `{…}` or `(…)` may close lines below, whatever their indentation.
        while let Some(joint) = is_element(&content).then(|| parse_element_head(&content).open).flatten() {
            let Some((_, next)) = lines.get(i) else { break };
            content.push(joint);
            content.push_str(without_comment(next.trim_start()));
            joined = true;
            i += 1;
        }
        // Trailing-comma Ruby continuations (`= react_component :video,`, `%p= t key,`). The joined code maps to the
        // first line's range (spans clamp, below, once the line is compiled).
        if ruby_tail_can_continue(&content) {
            while content.trim_end().ends_with(',') && i < lines.len() {
                let (_, cont_line) = lines[i];
                i += 1;
                content.push(' ');
                content.push_str(cont_line.trim_start());
                joined = true;
            }
        }

        let code = content.strip_prefix('-').filter(|c| !c.starts_with('#')).map(str::trim_start);
        let middle = code.is_some_and(is_middle_marker);
        c.close_to(indent, middle);
        let map_start = c.map.len();
        c.line(&content, indent, line_start);
        if let Some(code) = code.filter(|_| !middle) {
            let frame = Frame { indent, close: Close::RubyEnd, capture: Capture::None, ruby_block: false };
            match opens_passthrough_block(code) {
                true if !has_children(&lines, i, indent) => {
                    if let Some(adopter) = adopter(&lines, i, indent, &adopters) {
                        c.stack.pop();
                        adopters.push(adopter);
                    }
                }
                false if adopters.contains(&at) => c.stack.push(frame),
                _ => {}
            }
        }
        if joined {
            // The segments this line pushed were sized from the JOINED
            // string, so `e_end` can run past the first source line's
            // end (roundhouse#1048) — clamp it back so a translated
            // offset never lands on bytes the continuation's own
            // indentation/newline folding invented.
            let first_line_end = (line_start + line.len()) as u32;
            for seg in &mut c.map[map_start..] {
                seg.e_start = seg.e_start.min(first_line_end);
                seg.e_end = seg.e_end.min(first_line_end);
            }
        }
    }

    while let Some(f) = c.stack.pop() {
        c.emit_close(&f);
    }
    c.out.push_str("_buf\n");
    (c.out, c.map)
}

fn has_children(lines: &[(usize, &str)], next: usize, indent: usize) -> bool {
    lines[next..].iter().find(|(_, l)| !l.trim().is_empty()).is_some_and(|(_, l)| leading_ws_len(l) > indent)
}

/// `- xs.each do |x|` with `- y = x` beside it, not under it, and the block's lines under that one: Haml writes an `end`
/// after whatever a `-` line has under it, so it is the later line that closes the block.
fn adopter(lines: &[(usize, &str)], next: usize, indent: usize, taken: &[usize]) -> Option<usize> {
    let mut open = 0;
    for (n, (_, line)) in lines.iter().enumerate().skip(next).filter(|(_, (_, l))| !l.trim().is_empty()) {
        match leading_ws_len(line) {
            deeper if deeper > indent => continue,
            shallower if shallower < indent => return None,
            _ => {}
        }
        let Some(code) = line.trim_start().strip_prefix('-').filter(|c| !c.starts_with('#')) else { continue };
        if is_middle_marker(code) {
            return None;
        }
        match (opens_passthrough_block(code), has_children(lines, n + 1, indent) && !code.trim_end().ends_with(',')) {
            (true, false) => open += 1,
            (false, true) if open > 0 => open -= 1,
            (false, true) if !taken.contains(&n) => return Some(n),
            _ => {}
        }
    }
    None
}

fn is_piped(line: &str) -> bool {
    line.trim_end().strip_suffix('|').is_some_and(|l| l.ends_with(' ') && !is_block_expr(line))
}

/// A line joined into an attribute hash. A `#` comment would swallow what is written after it.
fn without_comment(line: &str) -> &str {
    let (mut quote, mut previous) = (None, ' ');
    let mut chars = line.char_indices();
    while let Some((i, ch)) = chars.next() {
        match quote {
            Some(_) if ch == '\\' => {
                chars.next();
            }
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if matches!(ch, '\'' | '"') => quote = Some(ch),
            None if ch == '#' && previous.is_whitespace() && !line[i..].starts_with("#{") => return &line[..i],
            None => {}
        }
        previous = ch;
    }
    line
}

fn is_element(content: &str) -> bool {
    match content.as_bytes() {
        [b'%', ..] => true,
        [b'.' | b'#', next, ..] => is_class_char(*next),
        _ => false,
    }
}

fn unsupported(message: impl Into<String>) {
    crate::ingest::survey::record(&crate::ingest::IngestError::Unsupported { file: String::new(), message: message.into() });
}

pub(crate) struct Compiler {
    pub(crate) out: String,
    pub(crate) map: Vec<ErbSegment>,
    pub(crate) stack: Vec<Frame>,
}

impl Compiler {
    /// Append a static buffer text chunk (no segment — synthesized glue).
    pub(crate) fn text(&mut self, s: &str) {
        self.out.push_str("_buf = _buf + ");
        self.out.push_str(&ruby_string_literal(s));
        self.out.push('\n');
    }

    /// Append a template-derived buffer text chunk, mapped back to its
    /// source range so text diagnostics attribute correctly.
    pub(crate) fn text_mapped(&mut self, s: &str, e_start: usize, e_end: usize) {
        self.out.push_str("_buf = _buf + ");
        let c_start = self.out.len();
        self.out.push_str(&ruby_string_literal(s));
        self.seg(c_start, e_start, e_end);
        self.out.push('\n');
    }

    /// Emit raw Ruby code (a `- code` line / `:ruby` body line), mapped to
    /// its template range.
    pub(crate) fn code(&mut self, code: &str, e_start: usize) {
        let c_start = self.out.len();
        self.out.push_str(code);
        self.seg(c_start, e_start, e_start + code.len());
        self.out.push('\n');
    }

    pub(crate) fn seg(&mut self, c_start: usize, e_start: usize, e_end: usize) {
        self.map.push(ErbSegment {
            c_start: c_start as u32,
            c_end: self.out.len() as u32,
            e_start: e_start as u32,
            e_end: e_end as u32,
        });
    }

    /// Close every frame at or below `indent`. A middle marker
    /// (`else`/`when`/…) at the same indent as a Ruby block keeps that
    /// block open so the marker continues it.
    pub(crate) fn close_to(&mut self, indent: usize, middle: bool) {
        while let Some(top) = self.stack.last() {
            if top.indent < indent {
                break;
            }
            if middle && top.indent == indent && top.ruby_block {
                break;
            }
            let f = self.stack.pop().unwrap();
            self.emit_close(&f);
        }
    }

    pub(crate) fn emit_close(&mut self, f: &Frame) {
        match &f.close {
            Close::Tag(tag) => self.text(&format!("</{tag}>")),
            Close::RubyEnd => self.out.push_str("end\n"),
            Close::OutputEnd => self.out.push_str("end).to_s\n"),
            Close::Text(t) => self.text(t),
            Close::Nothing => {}
        }
    }

    /// Compile one (already continuation-joined) HAML line.
    fn line(&mut self, content: &str, indent: usize, line_start: usize) {
        let e_base = line_start + indent;
        let first = content.as_bytes()[0];

        // `-#` HAML comment — drop the line and any nested block.
        if content.starts_with("-#") {
            self.stack.push(Frame {
                indent,
                close: Close::Nothing,
                capture: Capture::Skip,
                ruby_block: false,
            });
            return;
        }

        // What a marker of `n` bytes is followed by, and where that starts.
        let after = |n: usize| {
            let rest = &content[n..];
            (rest.trim(), e_base + n + leading_ws_len(rest))
        };
        let text_follows = |rest: &str| rest.starts_with(' ') || rest.starts_with("#{");
        match first {
            b'!' if content.starts_with("!!!") => {
                // `!!! XML` is for XHTML alone.
                if !content[3..].trim().to_ascii_lowercase().starts_with("xml") {
                    self.text("<!DOCTYPE html>\n");
                }
            }
            b'/' => self.comment(content[1..].trim(), indent),
            b'&' | b'!' if content[1..].starts_with("==") => self.written(after(3), first == b'!'),
            b'&' | b'!' if content[1..].starts_with(['=', '~']) => {
                let (expr, at) = after(2);
                self.output(expr, first == b'!', indent, at)
            }
            b'&' | b'!' if text_follows(&content[1..]) => self.written(after(1), first == b'!'),
            b'=' if content.starts_with("==") => self.written(after(2), false),
            b'=' | b'~' => {
                let (expr, at) = after(1);
                self.output(expr, false, indent, at)
            }
            b'-' => {
                let (code, at) = after(1);
                self.silent(code, indent, at)
            }
            _ if is_element(content) => self.element(content, indent, e_base),
            // `\` escapes the first char so a literal line can begin with `%`/`=`/etc.
            b'\\' => self.written((&content[1..], e_base + 1), false),
            _ => self.written((content, e_base), false),
        }
    }

    /// Text as HTML, whose `#{…}` are escaped unless `raw`.
    fn written(&mut self, (text, at): (&str, usize), raw: bool) {
        if !raw || !text.contains("#{") {
            return self.text_mapped(text, at, at + text.len());
        }
        self.expression(&ruby_string_literal(text), true, (at, at + text.len()));
    }

    /// An expression whose end is on a line of its own, so that a comment in it can't take the parentheses along.
    fn expression(&mut self, expr: &str, raw: bool, (start, end): (usize, usize)) {
        let raw = raw && !is_unescaped_call(expr);
        self.out.push_str(if raw { "_buf = _buf + (raw((" } else { "_buf = _buf + (" });
        let c_start = self.out.len();
        self.out.push_str(expr);
        self.seg(c_start, start, end);
        self.out.push_str(if raw { "\n))).to_s\n" } else { "\n).to_s\n" });
    }

    /// `/ text`, `/` over children, and `/[if IE]`.
    fn comment(&mut self, rest: &str, indent: usize) {
        let revealed = rest.starts_with("![");
        let rest = if revealed { &rest[1..] } else { rest };
        let (open, close, rest) = match rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            Some((condition, rest)) if revealed => (format!("<!--[{condition}]><!-->"), "<!--<![endif]-->", rest.trim()),
            Some((condition, rest)) => (format!("<!--[{condition}]>"), "<![endif]-->", rest.trim()),
            None => ("<!--".to_string(), "-->", rest),
        };
        if rest.is_empty() {
            self.text(&open);
            return self.stack.push(Frame { indent, close: Close::Text(close.to_string()), capture: Capture::None, ruby_block: false });
        }
        self.text(&format!("{open} {rest} {close}"));
    }

    /// `= expr` / `~ expr` / `!= expr` — buffer-output an expression,
    /// opening an output block when it ends in `do`/`{`.
    pub(crate) fn output(&mut self, expr: &str, raw: bool, indent: usize, e_start: usize) {
        if !is_block_expr(expr) {
            return self.expression(expr, raw, (e_start, e_start + expr.len()));
        }
        self.out.push_str("_buf = _buf + (");
        let c_start = self.out.len();
        self.out.push_str(expr);
        self.seg(c_start, e_start, e_start + expr.len());
        // `= form_with … do |f|` — same structural shape ERB produces
        // (`(EXPR do …  end).to_s`), so the view lowerer's block-yielder
        // handling treats it identically. Closes on dedent.
        self.out.push('\n');
        self.stack.push(Frame { indent, close: Close::OutputEnd, capture: Capture::None, ruby_block: false });
    }

    /// `- code` — passthrough Ruby. Opens a `end`-closed frame when it
    /// starts a block; middle markers (`else`/…) emit inline and continue
    /// the frame `close_to` kept open.
    pub(crate) fn silent(&mut self, code: &str, indent: usize, e_start: usize) {
        self.code(code, e_start);
        if is_middle_marker(code) {
            return;
        }
        if opens_passthrough_block(code) {
            self.stack.push(Frame {
                indent,
                close: Close::RubyEnd,
                capture: Capture::None,
                ruby_block: true,
            });
        }
    }

    /// `:name` over `body`, whose lines keep what they are indented beyond `flat`.
    fn filter(&mut self, name: &str, body: &[(usize, &str)], flat: usize) {
        let lines = body.iter().map(|(start, line)| {
            let cut = leading_ws_len(line).min(flat);
            (start + cut, line[cut..].trim_end())
        });
        if name == "ruby" {
            return lines.for_each(|(at, line)| self.code(line, at));
        }
        let at = body.first().map_or(0, |(start, _)| *start);
        let end = body.last().map_or(at, |(start, line)| start + line.len());
        let text = lines.map(|(_, line)| line).collect::<Vec<_>>().join("\n");
        let text = text.trim_end();
        let within = |open: &str, close: &str| {
            let lines: Vec<String> = text.split('\n').map(|l| format!("  {l}")).collect();
            format!("{open}\n{}\n{close}\n", lines.join("\n"))
        };
        match name {
            "javascript" => self.written_over(&within("<script>", "</script>"), (at, end)),
            "css" => self.written_over(&within("<style>", "</style>"), (at, end)),
            "plain" => self.written_over(&format!("{text}\n"), (at, end)),
            "escaped" if !text.contains("#{") => {
                let text = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;");
                self.text_mapped(&format!("{text}\n"), at, end);
            }
            _ => unsupported(format!("haml filter not supported: :{name}")),
        }
    }

    fn written_over(&mut self, text: &str, (at, end): (usize, usize)) {
        match text.contains("#{") {
            true => self.expression(&ruby_string_literal(text), true, (at, end)),
            false => self.text_mapped(text, at, end),
        }
    }

    pub(crate) fn html_comment(&mut self, rest: &str, indent: usize) {
        self.text("<!--");
        if !rest.is_empty() {
            self.text(&format!(" {rest}"));
        }
        self.stack.push(Frame {
            indent,
            close: Close::Text(" -->".to_string()),
            capture: Capture::None,
            ruby_block: false,
        });
    }

    /// `%tag.class#id{attrs}/ content` and `.class`/`#id` implicit divs.
    fn element(&mut self, content: &str, indent: usize, e_base: usize) {
        let mut head = parse_element_head(content);
        for (name, value) in std::mem::take(&mut head.html) {
            head.take_html(&name, value);
        }
        let tag = head.tag;

        // Open tag: static text when there's no `{…}` hash, else route the
        // merged attributes through the runtime `render_attrs` helper.
        match &head.attrs {
            None => {
                let mut open = format!("<{tag}");
                if !head.classes.is_empty() {
                    open.push_str(&format!(" class=\"{}\"", head.classes.join(" ")));
                }
                if let Some(id) = &head.id {
                    open.push_str(&format!(" id=\"{id}\""));
                }
                open.push('>');
                self.text(&open);
            }
            Some(body) => {
                self.text(&format!("<{tag}"));
                // Folded shortcut entries (`.class`/`#id`), skipping a key
                // the hash already sets.
                let mut shortcuts = String::new();
                // The `{…}` body, rewritten in place when a shortcut class
                // merges into a hash `class:` value (see below).
                let mut body = body.clone();
                if !head.classes.is_empty() {
                    match find_top_level_pair(&body, "class") {
                        Some(value_range) => {
                            let static_classes = head.classes.join(" ");
                            let value_text = &body[value_range.0..value_range.1];
                            match classify_class_value(value_text) {
                                ClassValue::Scalar(v) => {
                                    // Haml 7.5.1: static shortcut classes
                                    // first, in source order, then the
                                    // dynamic value (split on whitespace,
                                    // deduped, first occurrence wins); a
                                    // nil/false/"" dynamic value leaves the
                                    // static classes alone.
                                    let merged =
                                        format!("haml_class({static_classes:?}, {v})");
                                    body = splice(&body, value_range, &merged);
                                }
                                ClassValue::ArrayLiteral(elems) => {
                                    // A `[e1, …, en]` literal: each element
                                    // is Haml's own conditional-class slot
                                    // (`cond && "x"`), so chain the merge
                                    // left to right — same fold Haml's own
                                    // Array-flatten does, one element at a
                                    // time.
                                    let mut merged = format!("{static_classes:?}");
                                    for e in elems {
                                        merged = format!("haml_class({merged}, {e})");
                                    }
                                    body = splice(&body, value_range, &merged);
                                }
                                ClassValue::NonLiteralArray => {
                                    // A splat (`[*xs]`) or percent-literal
                                    // (`%w[...]`) Array the compiler cannot
                                    // chain at compile time (no literal
                                    // element list to fold one at a time).
                                    // Keep today's behavior for THIS
                                    // element: drop the shortcut classes
                                    // and pass the hash through unmerged.
                                    crate::ingest::survey::record(
                                        &crate::ingest::IngestError::Unsupported {
                                            file: String::new(),
                                            message: "haml class shortcut + hash class: non-literal array not supported".into(),
                                        },
                                    );
                                }
                            }
                        }
                        None => {
                            shortcuts.push_str(&format!("class: {:?}, ", head.classes.join(" ")));
                        }
                    }
                }
                let mut as_written = false;
                if let Some(id) = &head.id {
                    match find_top_level_pair(&body, "id") {
                        Some(range) => match classify_class_value(&body[range.0..range.1]) {
                            ClassValue::Scalar(v) => {
                                // `id:` alone reads the local of its name, where the Hash has it.
                                as_written |= v.trim().is_empty();
                                let v = if v.trim().is_empty() { " id" } else { v };
                                body = splice(&body, range, &format!(" haml_id({id:?}, {})", v.trim_start()));
                            }
                            ClassValue::ArrayLiteral(elems) => {
                                let merged = elems.iter().fold(format!("{id:?}"), |merged, e| format!("haml_id({merged}, {e})"));
                                body = splice(&body, range, &merged);
                            }
                            ClassValue::NonLiteralArray => crate::ingest::survey::record(&crate::ingest::IngestError::Unsupported {
                                file: String::new(),
                                message: "haml id shortcut + hash id: non-literal array not supported".into(),
                            }),
                        },
                        None => shortcuts.push_str(&format!("id: {id:?}, ")),
                    }
                }
                // The `{…}` body is either hash-literal contents (`a: 1, b: 2`)
                // or a bare hash expression (`%tag{ html_attributes }`); the
                // latter must NOT be wrapped in `{ }`.
                let hash_expr = if looks_like_hash_pairs(&body) {
                    let pairs = format!("{shortcuts}{body}");
                    format!("{{ {} }}", Some(&pairs).filter(|_| !as_written).and_then(|p| sorted_pairs(p, false)).unwrap_or(pairs))
                } else if shortcuts.is_empty() {
                    body.clone()
                } else {
                    format!("{{ {} }}.merge({body})", shortcuts.trim_end().trim_end_matches(','))
                };
                self.out.push_str("_buf = _buf + (render_attrs(");
                let c_start = self.out.len();
                self.out.push_str(&hash_expr);
                // Map the attribute code back to the `{…}` body's range.
                self.seg(c_start, head.attrs_range.0 + e_base, head.attrs_range.1 + e_base);
                self.out.push_str(")).to_s\n");
                self.text(">");
            }
        }

        let (value, off) = (head.value.as_str(), e_base + head.value_at);
        if head.self_close && !value.is_empty() {
            unsupported("haml self-closing tag with content");
        }
        if head.self_close || value.is_empty() && VOID_ELEMENTS.contains(&tag.as_str()) {
            return;
        }

        let raw = head.action == Some(b'!');
        let (output, inner) = match head.action {
            Some(b'&' | b'!') => match value.strip_prefix(['=', '~']) {
                Some(inner) => (true, inner),
                None => (false, value),
            },
            Some(_) => (true, value),
            None => (false, value),
        };
        let (output, inner) = match inner.strip_prefix('=') {
            Some(text) if output => (false, text),
            _ => (output, inner),
        };
        let off = off + (value.len() - inner.len()) + leading_ws_len(inner);
        let inner = inner.trim();
        if value.is_empty() {
            // Block element — children render, dedent emits `</tag>`.
            return self.stack.push(Frame { indent, close: Close::Tag(tag), capture: Capture::None, ruby_block: false });
        }
        match output {
            true => self.expression(inner, raw, (off, off + inner.len())),
            false => self.written((inner, off), raw),
        }
        self.text(&format!("</{tag}>"));
    }
}

/// Does the `{…}` attribute body look like hash-literal contents
/// (`key: val` / `'k' => v`, comma-separated pairs) rather than a single
/// bare hash expression (`html_attributes`)? Scans at brace/paren/bracket
/// depth 0, skipping string contents.
fn looks_like_hash_pairs(body: &str) -> bool {
    let bytes = body.as_bytes();
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' | b'"' => quote = Some(b),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => return true,
            b'=' if depth == 0 && bytes.get(i + 1) == Some(&b'>') => return true,
            b':' if depth == 0 => {
                // A `key:` pair separator — not `::` and not a `:symbol`.
                let prev = if i > 0 { bytes[i - 1] } else { b' ' };
                let next = bytes.get(i + 1).copied().unwrap_or(b' ');
                if prev != b':' && next == b' ' {
                    return true;
                }
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// Split `s` on top-level commas (depth 0, outside string literals),
/// respecting nesting of `()`/`[]`/`{}`. Shared by the `{…}` body's own
/// pair split and an Array literal's element split.
fn split_top_level_commas(s: &str) -> Vec<&str> {
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut start = 0usize;
    let mut parts = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' | b'"' => quote = Some(b),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&s[start..]);
    parts
}

/// Byte offset, within `group`, of the first top-level `key`/`value`
/// separator (`=>` or a shorthand `key:` colon) — same colon rule as
/// `looks_like_hash_pairs`. Returns `(sep_start, sep_end)`. `None` for a
/// group with no separator at all (a bare `**opts` spread, not a pair).
fn find_top_level_separator(group: &str) -> Option<(usize, usize)> {
    let bytes = group.as_bytes();
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' | b'"' => quote = Some(b),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'=' if depth == 0 && bytes.get(i + 1) == Some(&b'>') => return Some((i, i + 2)),
            b':' if depth == 0 => {
                let prev = if i > 0 { bytes[i - 1] } else { b' ' };
                let next = bytes.get(i + 1).copied().unwrap_or(b' ');
                if prev != b':' && next == b' ' {
                    return Some((i, i + 1));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Trim ASCII whitespace off `body[start..end]`, returning adjusted
/// byte offsets (so a caller keeps mapping into the original body text
/// rather than a copy).
fn trim_range(body: &str, mut start: usize, mut end: usize) -> (usize, usize) {
    let bytes = body.as_bytes();
    while start < end && bytes[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    (start, end)
}

/// A hash-literal key, normalized to the name it binds — `class` for
/// `class:`, `:class`, `'class'` and `"class"` alike (Symbol vs String
/// keys render the same attribute name downstream), `None` for anything
/// else (a computed key, an empty key, `::Const`, …).
fn normalize_hash_key(key_text: &str) -> Option<String> {
    let t = key_text.trim();
    if let Some(rest) = t.strip_prefix(':') {
        if rest.starts_with(':') {
            return None;
        }
        return Some(rest.trim().to_string());
    }
    if t.len() >= 2 {
        let bytes = t.as_bytes();
        let quoted = (bytes[0] == b'\'' && bytes[t.len() - 1] == b'\'')
            || (bytes[0] == b'"' && bytes[t.len() - 1] == b'"');
        if quoted {
            return Some(t[1..t.len() - 1].to_string());
        }
    }
    if !t.is_empty() && t.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
        return Some(t.to_string());
    }
    None
}

/// Find the top-level pair of `name` in a `{…}` hash-literal body, for `class` any
/// of `class:`, `:class =>`, `'class' =>`, `"class" =>`. Scans top-level
/// COMMA groups first, then each group's own key/value separator, so a
/// prior key's NESTED hash (`data: { class: … }`) sits at depth 1 inside
/// ITS OWN group and is never visited as a group of its own, and
/// `subclass:` normalizes to `"subclass"` (its colon is the first
/// separator for THAT pair's whole key), not `"class"`. Returns the
/// trimmed byte range of the pair's VALUE.
fn find_top_level_pair(body: &str, name: &str) -> Option<(usize, usize)> {
    for (start, end) in top_level_group_ranges(body) {
        let group = &body[start..end];
        let Some((sep_start, sep_end)) = find_top_level_separator(group) else {
            // No separator in this group at all (a bare `**opts` spread,
            // not a `key: value` pair) — keep scanning the other groups.
            continue;
        };
        let key = &group[..sep_start];
        if normalize_hash_key(key).as_deref() == Some(name) {
            return Some(trim_range(body, start + sep_end, end));
        }
    }
    None
}

/// The pairs in the order Haml writes and evaluates them, by name, a literal `data:` / `aria:` Hash's too. `None` where
/// they are so already, or a key is not known here (`**opts`, `key => 1`), which Haml sorts as it renders.
fn sorted_pairs(body: &str, nested: bool) -> Option<String> {
    let mut pairs = Vec::new();
    let mut reordered = false;
    let (mut effects, mut reads, mut assigns) = (0, false, false);
    for (start, end) in top_level_group_ranges(body) {
        let group = body[start..end].trim();
        if group.is_empty() {
            continue;
        }
        let (at, value_at) = find_top_level_separator(group)?;
        let key = group[..at].trim();
        let quoted = key.starts_with([':', '\'', '"']);
        if key.contains("#{") || (!quoted && group[at..value_at].contains("=>")) {
            return None;
        }
        // Not dasherized at the top level, where Haml writes the name as given.
        let name = normalize_hash_key(key).map(|n| match key.strip_prefix(':').and_then(normalize_hash_key) {
            // Its own quotes alone: `:"'z'"` is named `'z'`.
            Some(name) if n.starts_with(['"', '\'']) => name,
            _ => n,
        }).map(|n| if nested { n.replace('_', "-") } else { n })?;
        let value = group[value_at..].trim();
        // Haml leaves a Hash with a bare `a:` in it to run time, in its source order.
        if value.is_empty() {
            return None;
        }
        effects += usize::from(!is_plain_read(value));
        reads |= value.starts_with(|c: char| c == '@' || c.is_alphabetic() || c == '_') && !matches!(value, "true" | "false" | "nil");
        assigns |= value.contains('=') || value.contains("<<");
        let inner = matches!(name.as_str(), "data" | "aria")
            .then(|| value.strip_prefix('{')?.strip_suffix('}'))
            .flatten()
            .filter(|_| !nested && bracket_spans_whole(value))
            .and_then(|inner| sorted_pairs(inner, true));
        reordered |= inner.is_some();
        let text = inner.map_or_else(|| group.to_string(), |inner| format!("{} {{ {inner} }}", &group[..value_at]));
        pairs.push((name, text));
    }
    // Not a nested Hash whose values may act on one another: Haml evaluates that one as written, and sorts what it renders.
    if nested && (effects > 1 || (assigns && reads)) {
        return None;
    }
    reordered |= !pairs.is_sorted_by(|a, b| a.0 <= b.0);
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    reordered.then(|| pairs.into_iter().map(|(_, text)| text).collect::<Vec<_>>().join(", "))
}

/// A literal with no interpolation, or a local, ivar or constant.
fn is_plain_read(value: &str) -> bool {
    if value.starts_with(['"', '\'']) {
        return !value.contains("#{");
    }
    let name = value.strip_prefix(':').or_else(|| value.strip_prefix('@')).unwrap_or(value);
    name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

fn top_level_group_ranges(body: &str) -> Vec<(usize, usize)> {
    split_top_level_commas(body)
        .into_iter()
        .scan(0usize, |pos, part| {
            let start = *pos;
            let end = start + part.len();
            *pos = end + 1; // + the comma `split_top_level_commas` consumed
            Some((start, end))
        })
        .collect()
}

/// A hash `class:` value's shape, for merging a shortcut class into it.
enum ClassValue<'a> {
    /// A String/Symbol/nil/conditional/method-call/… value — passed to
    /// `haml_class` as a single scalar argument.
    Scalar(&'a str),
    /// A `[e1, …, en]` Array LITERAL with no splat — each element is
    /// Haml's own conditional-class slot, chained into the merge one at
    /// a time.
    ArrayLiteral(Vec<&'a str>),
    /// An Array-producing form the compiler cannot decompose at compile
    /// time: a splat element (`[*xs]`) or a percent literal (`%w[...]`,
    /// `%i[...]`). Not merged — see the `NonLiteralArray` survey gap in
    /// `element`.
    NonLiteralArray,
}

/// Is `value` a `%w[...]`/`%i[...]`/`%W[...]`/`%I[...]` percent-literal
/// Array? (Any percent-literal delimiter is accepted, not only `[…]`.)
fn is_percent_array_literal(value: &str) -> bool {
    for prefix in ["%w", "%i", "%W", "%I"] {
        if let Some(rest) = value.strip_prefix(prefix) {
            if rest.starts_with(['[', '(', '{', '<']) {
                return true;
            }
        }
    }
    false
}

/// Does `s` (already trimmed) consist of exactly ONE bracketed group —
/// i.e. the first `[` only returns to depth 0 at `s`'s last byte, not
/// partway through (`[1] + [2]` is two groups, not one Array literal)?
fn bracket_spans_whole(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' | b'"' => quote = Some(b),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 && i != bytes.len() - 1 {
                    return false;
                }
            }
            _ => {}
        }
        i += 1;
    }
    depth == 0
}

/// Classify a hash `class:` value's (trimmed) source text for merging a
/// shortcut class into it — see `ClassValue`.
fn classify_class_value(value: &str) -> ClassValue<'_> {
    let trimmed = value.trim();
    if is_percent_array_literal(trimmed) {
        return ClassValue::NonLiteralArray;
    }
    if trimmed.len() >= 2 && trimmed.starts_with('[') && trimmed.ends_with(']') && bracket_spans_whole(trimmed) {
        let inner = &trimmed[1..trimmed.len() - 1];
        let elems: Vec<&str> = split_top_level_commas(inner)
            .into_iter()
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .collect();
        if elems.iter().any(|e| e.starts_with('*')) {
            return ClassValue::NonLiteralArray;
        }
        return ClassValue::ArrayLiteral(elems);
    }
    ClassValue::Scalar(trimmed)
}

/// Replace `body[range.0..range.1]` with `replacement`.
fn splice(body: &str, range: (usize, usize), replacement: &str) -> String {
    format!("{}{}{}", &body[..range.0], replacement, &body[range.1..])
}

/// Does this line's content carry a Ruby tail that a trailing comma could
/// continue onto the next line? True for output/silent lines and for
/// elements with inline `=` output; false for plain text (so `%p Hello,`
/// is not mis-joined).
fn ruby_tail_can_continue(content: &str) -> bool {
    match content.as_bytes() {
        [b'=', b'=', ..] | [b'-', b'#', ..] | [b'&' | b'!', b'=', b'=', ..] => false,
        [b'=' | b'~' | b'-', ..] | [b'&' | b'!', b'=' | b'~', ..] => true,
        _ if is_element(content) => {
            let head = parse_element_head(content);
            match head.action {
                Some(b'=' | b'~') => !head.value.starts_with('='),
                Some(b'&' | b'!') => head.value.starts_with(['=', '~']) && !head.value.starts_with("=="),
                _ => false,
            }
        }
        _ => false,
    }
}

#[derive(Default)]
struct ElementHead {
    tag: String,
    classes: Vec<String>,
    id: Option<String>,
    /// The `{…}` attribute-hash body (without braces), if present.
    attrs: Option<String>,
    /// Byte range of `attrs` within the *line content* (for span mapping).
    attrs_range: (usize, usize),
    /// The `(name="value")` attributes, each value as Ruby.
    html: Vec<(String, String)>,
    self_close: bool,
    /// `=`, `~`, `&` or `!` before the value.
    action: Option<u8>,
    value: String,
    value_at: usize,
    /// The attributes go on in the next line, joined by this.
    open: Option<char>,
}

impl ElementHead {
    /// An attribute of `(…)`: the `{…}` beside it goes before it, but for a class or an id, which are put together.
    fn take_html(&mut self, name: &str, value: String) {
        let literal = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')).filter(|v| !v.contains(['#', '\\']));
        let body = self.attrs.get_or_insert_default();
        let given = find_top_level_pair(body, name).is_some();
        match (name, literal) {
            ("class", Some(classes)) => return self.classes.extend(classes.split_whitespace().map(str::to_string)),
            ("id", Some(id)) => return self.id = Some(self.id.iter().map(String::as_str).chain([id]).collect::<Vec<_>>().join("_")),
            ("class" | "id", None) if given => return unsupported(format!("haml `{name}` in both `(…)` and `{{…}}`")),
            _ if given => return,
            _ if !body.is_empty() && !looks_like_hash_pairs(body) => return unsupported("haml `(…)` attributes beside a hash not written out"),
            _ => {}
        }
        *body = format!("{name:?}: {value}{}{body}", if body.is_empty() { "" } else { ", " });
    }
}

/// Parse the `%tag.class#id{attrs}/` head of an element line.
fn parse_element_head(content: &str) -> ElementHead {
    let bytes = content.as_bytes();
    let run = |from: usize, of: fn(u8) -> bool| from + bytes[from..].iter().take_while(|b| of(**b)).count();
    let mut head = ElementHead::default();
    let mut pos = 0;
    if bytes[0] == b'%' {
        pos = run(1, |b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'));
        head.tag = content[1..pos].to_string();
    }
    if head.tag.is_empty() {
        head.tag.push_str("div");
    }
    while let Some(kind @ (b'.' | b'#')) = bytes.get(pos) {
        let end = run(pos + 1, is_class_char);
        let name = content[pos + 1..end].to_string();
        if name.is_empty() {
            unsupported("haml element with an empty class or id");
        } else if *kind == b'.' {
            head.classes.push(name);
        } else {
            head.id = Some(name);
        }
        pos = end;
    }

    let (mut hash, mut html, mut object) = (false, false, false);
    loop {
        match bytes.get(pos) {
            Some(b'{') if !hash => {
                hash = true;
                // The scanner reads an interpolation, so it is given one.
                let Some(end) = interpolation_end(&format!("#{}", &content[pos..])) else {
                    head.open = Some('\n');
                    return head;
                };
                let end = pos + end - 1;
                head.attrs_range = (pos + 1, end - 1);
                head.attrs = Some(content[pos + 1..end - 1].trim().to_string());
                pos = end;
            }
            Some(b'(') if !html => {
                html = true;
                match html_attributes(&content[pos + 1..]) {
                    Some((attributes, len)) => {
                        head.html = attributes;
                        pos += 1 + len;
                    }
                    None => {
                        head.open = Some(' ');
                        return head;
                    }
                }
            }
            Some(b'[') if !object => {
                object = true;
                unsupported("haml object reference `%tag[object]`");
                pos = content[pos..].find(']').map_or(content.len(), |n| pos + n + 1);
            }
            _ => break,
        }
    }

    // `<`/`>` whitespace removal, parsed and not applied.
    pos += ["<>", "><", ">", "<"].iter().find(|m| content[pos..].starts_with(**m)).map_or(0, |m| m.len());
    match bytes.get(pos) {
        Some(b'/') => head.self_close = true,
        Some(action @ (b'=' | b'~' | b'&' | b'!')) => head.action = Some(*action),
        _ => pos = pos.wrapping_sub(1),
    }
    pos = pos.wrapping_add(1);
    head.value_at = pos + leading_ws_len(&content[pos..]);
    head.value = content[pos..].trim().to_string();
    head
}

/// `name="value" other=@read flag)`, and its length. `None` where it doesn't close in this text.
fn html_attributes(text: &str) -> Option<(Vec<(String, String)>, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    loop {
        at += leading_ws_len(&text[at..]);
        let rest = &text[at..];
        if rest.starts_with(')') {
            return Some((out, at + 1));
        }
        let name = rest.find(|c: char| !(c.is_alphanumeric() || "-:@#_.".contains(c))).filter(|n| *n > 0);
        let Some(name) = name else {
            if !rest.is_empty() {
                unsupported("haml `(…)` attributes that don't parse");
                return Some((out, text.len()));
            }
            return None;
        };
        let (name, after) = (&rest[..name], rest[name..].trim_start());
        let Some(value) = after.strip_prefix('=').map(str::trim_start) else {
            out.push((name.to_string(), "true".to_string()));
            at = text.len() - after.len();
            continue;
        };
        let (value, len) = match value.chars().next()? {
            quote @ ('"' | '\'') => {
                let len = quoted_len(&value[1..], quote)?;
                (ruby_string_literal(&value[1..1 + len]), len + 2)
            }
            _ => {
                let len = value.find(|c: char| !(c.is_alphanumeric() || "@$_".contains(c))).unwrap_or(value.len());
                (value[..len].to_string(), len)
            }
        };
        out.push((name.to_string(), value));
        at = text.len() - (after[after.find('=').map_or(0, |n| n + 1)..].trim_start().len() - len);
    }
}

/// How long the text is before `quote`, the quotes inside a `#{…}` aside.
fn quoted_len(text: &str, quote: char) -> Option<usize> {
    let mut at = 0;
    while let Some(ch) = text[at..].chars().next() {
        if ch == quote {
            return Some(at);
        }
        if ch == '\\' {
            unsupported("haml `(…)` attribute with a backslash");
        }
        at += text[at..].starts_with("#{").then(|| interpolation_end(&text[at..])).flatten().unwrap_or(ch.len_utf8());
    }
    None
}

fn is_class_char(b: u8) -> bool {
    is_name_char(b) || matches!(b, b':' | b'@')
}

pub(crate) fn is_name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

/// Split into `(byte_offset, line_without_newline)` pairs.
pub(crate) fn split_lines(source: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, b) in source.bytes().enumerate() {
        if b == b'\n' {
            out.push((start, &source[start..i]));
            start = i + 1;
        }
    }
    if start < source.len() {
        out.push((start, &source[start..]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_tag_and_class_shortcut() {
        let (ruby, _) = compile_haml_mapped("%p hello\n.box\n");
        assert!(ruby.contains("_buf = _buf + \"<p>\""), "got:\n{ruby}");
        assert!(ruby.contains("_buf = _buf + \"hello\""));
        assert!(ruby.contains("_buf = _buf + \"</p>\""));
        assert!(ruby.contains("_buf = _buf + \"<div class=\\\"box\\\">\""));
        assert!(ruby.contains("_buf = _buf + \"</div>\""));
    }

    #[test]
    fn inline_output_and_id() {
        let (ruby, _) = compile_haml_mapped("%h1#title= @post.name\n");
        assert!(ruby.contains("<h1 id=\\\"title\\\">"), "got:\n{ruby}");
        assert!(ruby.contains("_buf = _buf + (@post.name\n).to_s"), "got:\n{ruby}");
        assert!(ruby.contains("</h1>"));
    }

    #[test]
    fn silent_block_closes_with_end() {
        let (ruby, _) = compile_haml_mapped("- if x\n  %p yes\n");
        assert!(ruby.contains("if x\n"), "got:\n{ruby}");
        assert!(ruby.contains("<p>"));
        assert!(ruby.trim_end().contains("end\n"), "block must close: {ruby}");
    }

    #[test]
    fn if_else_middle_marker_keeps_block_open() {
        let (ruby, _) = compile_haml_mapped("- if x\n  a\n- else\n  b\n");
        // exactly one `end`, with `else` continuing the block.
        assert_eq!(ruby.matches("\nend\n").count(), 1, "got:\n{ruby}");
        assert!(ruby.contains("else\n"), "got:\n{ruby}");
    }

    #[test]
    fn output_do_block_closes_with_end_to_s() {
        let (ruby, _) = compile_haml_mapped("= form_with model: @p do |f|\n  %p inner\n");
        assert!(ruby.contains("_buf = _buf + (form_with model: @p do |f|"), "got:\n{ruby}");
        assert!(ruby.contains("end).to_s"), "got:\n{ruby}");
    }

    #[test]
    fn attribute_hash_via_render_attrs() {
        let (ruby, _) = compile_haml_mapped("%a{href: url, data: { id: x }} link\n");
        assert!(ruby.contains("render_attrs({ data: { id: x }, href: url })"), "got:\n{ruby}");
        assert!(ruby.contains("_buf = _buf + \"<a\""));
    }

    #[test]
    fn class_shortcut_folds_into_attr_hash() {
        let (ruby, _) = compile_haml_mapped("%span.flag{title: t}\n");
        assert!(ruby.contains("render_attrs({ class: \"flag\", title: t })"), "got:\n{ruby}");
    }

    #[test]
    fn class_shortcut_merges_a_scalar_hash_class_via_haml_class() {
        let (ruby, _) = compile_haml_mapped(".gadget{ class: @key }\n");
        assert!(
            ruby.contains("render_attrs({ class: haml_class(\"gadget\", @key) })"),
            "got:\n{ruby}"
        );
    }

    #[test]
    fn class_shortcut_merges_a_conditional_hash_class() {
        let (ruby, _) = compile_haml_mapped(".gadget{ class: @flag ? 'on' : 'off' }\n");
        assert!(
            ruby.contains("render_attrs({ class: haml_class(\"gadget\", @flag ? 'on' : 'off') })"),
            "got:\n{ruby}"
        );
    }

    #[test]
    fn class_shortcut_chains_an_array_literal_hash_class() {
        let (ruby, _) =
            compile_haml_mapped(".gadget{ class: [@flag && 'hot', @other && 'cold'] }\n");
        assert!(
            ruby.contains(
                "render_attrs({ class: haml_class(haml_class(\"gadget\", @flag && 'hot'), @other && 'cold') })"
            ),
            "got:\n{ruby}"
        );
    }

    #[test]
    fn class_shortcut_merges_a_hash_rocket_symbol_class_key() {
        // The key spelling is left alone — only the VALUE is rewritten.
        let (ruby, _) = compile_haml_mapped(".gadget{ :class => @key }\n");
        assert!(
            ruby.contains("render_attrs({ :class => haml_class(\"gadget\", @key) })"),
            "got:\n{ruby}"
        );
    }

    #[test]
    fn class_shortcut_merges_a_hash_rocket_string_class_key() {
        let (ruby, _) = compile_haml_mapped(".gadget{ 'class' => @key }\n");
        assert!(
            ruby.contains("render_attrs({ 'class' => haml_class(\"gadget\", @key) })"),
            "got:\n{ruby}"
        );
        let (ruby, _) = compile_haml_mapped(".gadget{ \"class\" => @key }\n");
        assert!(
            ruby.contains("render_attrs({ \"class\" => haml_class(\"gadget\", @key) })"),
            "got:\n{ruby}"
        );
    }

    #[test]
    fn subclass_key_is_not_mistaken_for_class() {
        // `subclass:` must not be detected as the `class:` merge key —
        // the shortcut folds as it does with no hash `class:` at all.
        let (ruby, _) = compile_haml_mapped(".gadget{ subclass: @key }\n");
        assert!(
            ruby.contains("render_attrs({ class: \"gadget\", subclass: @key })"),
            "got:\n{ruby}"
        );
    }

    #[test]
    fn nested_data_class_is_not_mistaken_for_top_level_class() {
        // `data: { class: … }`'s `class:` sits inside `data`'s nested
        // hash (depth > 0) — not the top-level `class:` merge key.
        let (ruby, _) = compile_haml_mapped(".gadget{ data: { class: 'x' } }\n");
        assert!(
            ruby.contains("render_attrs({ class: \"gadget\", data: { class: 'x' } })"),
            "got:\n{ruby}"
        );
    }

    #[test]
    fn non_literal_array_hash_class_records_a_survey_gap() {
        // A splat/percent-literal Array can't be chained at compile
        // time — keep today's drop-and-passthrough behavior and pin the
        // gap this records instead of silently mis-merging it.
        crate::ingest::survey::activate();
        let (ruby, _) = compile_haml_mapped(".gadget{ class: [*@tags] }\n");
        assert!(
            ruby.contains("render_attrs({ class: [*@tags] })"),
            "shortcut must be dropped, not merged:\n{ruby}"
        );
        assert!(
            crate::ingest::survey::recorded().iter().any(|g| g
                .contains("haml class shortcut + hash class: non-literal array not supported")),
            "expected the non-literal-array gap to be recorded"
        );

        crate::ingest::survey::activate();
        let (ruby, _) = compile_haml_mapped(".gadget{ class: %w[a b] }\n");
        assert!(
            ruby.contains("render_attrs({ class: %w[a b] })"),
            "shortcut must be dropped, not merged:\n{ruby}"
        );
        assert!(
            crate::ingest::survey::recorded().iter().any(|g| g
                .contains("haml class shortcut + hash class: non-literal array not supported")),
            "expected the non-literal-array gap to be recorded"
        );
    }

    #[test]
    fn void_and_self_close_have_no_close_tag() {
        let (ruby, _) = compile_haml_mapped("%hr.spacer/\n%br\n%meta{name: x}\n");
        assert!(!ruby.contains("</hr>"), "got:\n{ruby}");
        assert!(!ruby.contains("</br>"));
        assert!(!ruby.contains("</meta>"));
    }

    #[test]
    fn ruby_filter_emits_body_as_code() {
        let (ruby, _) = compile_haml_mapped(":ruby\n  primary.item :x, y\n");
        assert!(ruby.contains("primary.item :x, y\n"), "got:\n{ruby}");
        assert!(!ruby.contains("\"primary"), "filter body must be code, not text: {ruby}");
    }

    #[test]
    fn comment_is_dropped() {
        let (ruby, _) = compile_haml_mapped("-# hidden\n%p shown\n");
        assert!(!ruby.contains("hidden"), "got:\n{ruby}");
        assert!(ruby.contains("<p>"));
    }

    #[test]
    fn nesting_closes_on_dedent() {
        let (ruby, _) = compile_haml_mapped(".outer\n  .inner\n    = x\n");
        // Both divs open and both close, in order.
        let opens = ruby.matches("<div class=").count();
        let closes = ruby.matches("</div>").count();
        assert_eq!(opens, 2, "got:\n{ruby}");
        assert_eq!(closes, 2, "got:\n{ruby}");
    }

    // --- regressions found against real Mastodon HAML ---

    #[test]
    fn hash_interpolation_line_is_text_not_id() {
        // `#{expr}` at line start is interpolated text, not an `#id` div.
        let (ruby, _) = compile_haml_mapped("#{n + 1}.\n");
        assert!(ruby.contains("_buf = _buf + \"#{n + 1}.\""), "got:\n{ruby}");
        assert!(!ruby.contains("id="), "got:\n{ruby}");
    }

    #[test]
    fn trailing_ruby_comment_does_not_break_closer() {
        let (ruby, _) = compile_haml_mapped("= f.hidden_field :id if x # note\n");
        assert!(ruby.contains("# note\n).to_s"), "got:\n{ruby}");
    }

    #[test]
    fn bare_hash_expression_attrs_pass_through() {
        // `%tag{ a_hash_method }` — the body is the hash itself, not pairs.
        let (ruby, _) = compile_haml_mapped("%html{ html_attributes }\n");
        assert!(ruby.contains("render_attrs(html_attributes)"), "got:\n{ruby}");
    }

    #[test]
    fn inline_output_multiline_continuation_joins() {
        let (ruby, _) = compile_haml_mapped("%p= t key,\n  foo: 1\n");
        assert!(ruby.contains("t key, foo: 1"), "got:\n{ruby}");
    }

    #[test]
    fn program_has_buf_prologue_and_epilogue() {
        let (ruby, _) = compile_haml_mapped("%p hi\n");
        assert!(ruby.starts_with("_buf = \"\"\n"));
        assert_eq!(ruby.trim_end().lines().last(), Some("_buf"));
    }

    /// Compiled before without a word, the first as `<li>[@loan] x</li>`.
    #[test]
    fn a_form_not_compiled_is_recorded() {
        for (page, says) in [
            ("%li[@loan] x", "haml object reference"),
            (".w-1/2 y", "haml self-closing tag with content"),
            ("%p.é x", "haml element with an empty class or id"),
            (":markdown\n  x", "haml filter not supported: :markdown"),
            ("%a(title=\"a\\\"b\") x", "haml `(…)` attribute with a backslash"),
            ("%a{ title: \"t\", class: @k }(class=@l) x", "haml `class` in both"),
            ("%a{ @given }(title=\"t\") x", "haml `(…)` attributes beside a hash not written out"),
            ("%a(+) x", "haml `(…)` attributes that don't parse"),
        ] {
            let ((ruby, _), gaps) = crate::ingest::survey::gaps_of(|| compile_haml_mapped(page));
            assert!(gaps.iter().any(|gap| gap.to_string().contains(says)), "{page}: {gaps:?}\n{ruby}");
        }
        let (_, gaps) = crate::ingest::survey::gaps_of(|| compile_haml_mapped("%a(title=\"t\"\n  lang=@l){ id: \"i\",\n  class: \"k\" }= @n\n"));
        assert!(gaps.is_empty(), "{gaps:?}");
    }
}
