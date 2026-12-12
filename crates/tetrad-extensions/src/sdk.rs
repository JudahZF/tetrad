//! The extension SDK, `@tetrad/extensions` (`sdk/` in the repository), and the static reading
//! of an extension's manifest from its TypeScript source.
//!
//! [`manifest_json`] reads `export default defineExtension({ ... })` as text: it tokenizes the
//! source and reads the literal values of the definition. It never runs the author's code, so a
//! build cannot be made to do anything by the extension it builds. Handler values (`run`,
//! `request`, `build`, `setup`, `on`) are skipped; metadata must be literal.

use serde_json::{Map, Value, json};

use crate::manifest::API_VERSION;

/// The files of the npm package `@tetrad/extensions`, by name. `tetrad-ext sdk` writes them out.
pub const SDK_FILES: [(&str, &str); 5] = [
    ("package.json", include_str!("../../../sdk/package.json")),
    ("index.js", include_str!("../../../sdk/index.js")),
    ("index.d.ts", include_str!("../../../sdk/index.d.ts")),
    (
        "generated/protocol.d.ts",
        include_str!("../../../sdk/generated/protocol.d.ts"),
    ),
    (
        "generated/manifest.schema.json",
        include_str!("../../../sdk/generated/manifest.schema.json"),
    ),
];

/// Each TypeScript permission and the manifest capability it becomes.
pub const PERMISSIONS: [(&str, &str); 25] = [
    ("midi.receive", "midiReceive"),
    ("midi.send", "midiSend"),
    ("controls.read", "controlsRead"),
    ("controls.edit", "controlsEdit"),
    ("storage", "storage"),
    ("blocks", "blocks"),
    ("usb", "usb"),
    ("remote", "remote"),
    ("ble", "ble"),
    ("scenes.read", "scenesRead"),
    ("scenes.select", "scenesSelect"),
    ("scenes.edit", "scenesEdit"),
    ("presets.read", "presetsRead"),
    ("presets.load", "presetsLoad"),
    ("presets.save", "presetsSave"),
    ("performance.read", "performanceRead"),
    ("performance.write", "performanceWrite"),
    ("grid.read", "gridRead"),
    ("grid.edit", "gridEdit"),
    ("library.read", "libraryRead"),
    ("library.edit", "libraryEdit"),
    ("meters.read", "metersRead"),
    ("mappings.read", "mappingsRead"),
    ("mappings.edit", "mappingsEdit"),
    ("inputs.read", "inputsRead"),
];

/// The capability the host gives an extension that declares triggers. Authors never list it.
const TRIGGERS_CAPABILITY: &str = "triggers";

const SCENES: [&str; 8] = ["A", "B", "C", "D", "E", "F", "G", "H"];

/// A source that `tetrad-ext` cannot read a manifest from, with the line it stopped at.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("line {line}: {message}")]
pub struct SdkError {
    pub line: usize,
    pub message: String,
}

/// The manifest JSON of the definition in `source` (an extension's `src/index.ts`), for
/// [`crate::manifest::Manifest`] to parse and validate.
pub fn manifest_json(source: &str) -> Result<Value, SdkError> {
    let tokens = lex(source)?;
    let line = |pos: usize| source[..pos.min(source.len())].matches('\n').count() + 1;
    let fail = |pos: usize, message: String| SdkError {
        line: line(pos),
        message,
    };
    let starts: Vec<usize> = (0..tokens.len())
        .filter(|&i| {
            matches!(
                &tokens[i..],
                [
                    Token { kind: Kind::Ident(e), .. },
                    Token { kind: Kind::Ident(d), .. },
                    Token { kind: Kind::Ident(f), .. },
                    Token { kind: Kind::Punct("("), .. },
                    ..
                ] if e == "export" && d == "default" && f == "defineExtension"
            )
        })
        .collect();
    let [start] = starts[..] else {
        return Err(fail(
            0,
            "the module needs exactly one `export default defineExtension({ ... })`".into(),
        ));
    };
    let mut parser = Parser {
        tokens: &tokens,
        pos: start + 4,
    };
    let at = parser.at();
    let Lit::Object(definition) = parser.value() else {
        return Err(fail(at, "defineExtension takes an object literal".into()));
    };
    compile(&definition).map_err(|(pos, message)| fail(pos, message))
}

// ---- Tokens ----------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Ident(String),
    Str(String),
    /// A template literal with substitutions: never a literal value.
    Template,
    Num(f64),
    /// A regular expression literal.
    Regex,
    Punct(&'static str),
}

#[derive(Debug, Clone, PartialEq)]
struct Token {
    kind: Kind,
    /// Byte offset in the source.
    pos: usize,
}

const PUNCTS: [&str; 23] = [
    "...", "=>", "?.", "(", ")", "[", "]", "{", "}", ",", ":", ";", ".", "<", ">", "=", "!", "?",
    "-", "+", "*", "&", "|",
];

/// Keywords after which `/` starts a regular expression.
const BEFORE_REGEX: [&str; 15] = [
    "return",
    "typeof",
    "instanceof",
    "in",
    "of",
    "new",
    "delete",
    "void",
    "throw",
    "case",
    "do",
    "else",
    "yield",
    "await",
    "extends",
];

fn lex(source: &str) -> Result<Vec<Token>, SdkError> {
    let bytes = source.as_bytes();
    let mut tokens: Vec<Token> = Vec::new();
    let mut i = 0;
    let fail = |pos: usize, message: &str| SdkError {
        line: source[..pos].matches('\n').count() + 1,
        message: message.into(),
    };
    while i < bytes.len() {
        let c = bytes[i];
        let rest = &source[i..];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if rest.starts_with("//") {
            i += rest.find('\n').unwrap_or(rest.len());
        } else if let Some(comment) = rest.strip_prefix("/*") {
            i += comment
                .find("*/")
                .ok_or_else(|| fail(i, "unterminated comment"))?
                + 4;
        } else if c == b'"' || c == b'\'' {
            let (text, end) = string(source, i).ok_or_else(|| fail(i, "unterminated string"))?;
            tokens.push(Token {
                kind: Kind::Str(text),
                pos: i,
            });
            i = end;
        } else if c == b'`' {
            let (text, end) =
                template(source, i).ok_or_else(|| fail(i, "unterminated template"))?;
            tokens.push(Token {
                kind: text.map_or(Kind::Template, Kind::Str),
                pos: i,
            });
            i = end;
        } else if c.is_ascii_digit()
            || (c == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            let hex = rest.starts_with("0x") || rest.starts_with("0X");
            let mut end = 0;
            while let Some(&b) = rest.as_bytes().get(end) {
                let sign = matches!(b, b'+' | b'-')
                    && !hex
                    && matches!(rest.as_bytes()[end - 1], b'e' | b'E');
                if !(b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || sign) {
                    break;
                }
                end += 1;
            }
            let text = rest[..end].replace('_', "");
            let value = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
                Some(digits) => u64::from_str_radix(digits, 16).map_or(f64::NAN, |n| n as f64),
                None => text.parse().unwrap_or(f64::NAN),
            };
            tokens.push(Token {
                kind: Kind::Num(value),
                pos: i,
            });
            i += end;
        } else if c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c >= 0x80 {
            let end = rest
                .find(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch == '$'))
                .unwrap_or(rest.len());
            tokens.push(Token {
                kind: Kind::Ident(rest[..end].into()),
                pos: i,
            });
            i += end;
        } else if c == b'/' && regex_allowed(tokens.last()) {
            tokens.push(Token {
                kind: Kind::Regex,
                pos: i,
            });
            i = regex(source, i).ok_or_else(|| fail(i, "unterminated regular expression"))?;
        } else {
            // Operators the parser never looks at become a neutral `?`.
            let (punct, len) = match PUNCTS.iter().find(|p| rest.starts_with(**p)) {
                Some(p) => (*p, p.len()),
                None => ("?", rest.chars().next().map_or(1, char::len_utf8)),
            };
            tokens.push(Token {
                kind: Kind::Punct(punct),
                pos: i,
            });
            i += len;
        }
    }
    Ok(tokens)
}

fn regex_allowed(previous: Option<&Token>) -> bool {
    match previous.map(|t| &t.kind) {
        None => true,
        Some(Kind::Punct(p)) => !matches!(*p, ")" | "]"),
        Some(Kind::Ident(word)) => BEFORE_REGEX.contains(&word.as_str()),
        Some(_) => false,
    }
}

/// The end of the regular expression literal at `start`.
fn regex(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut i = start + 1;
    let mut class = false;
    loop {
        match *bytes.get(i)? {
            b'\\' => i += 1,
            b'\n' => return None,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => break,
            _ => {}
        }
        i += 1;
    }
    i += 1;
    while bytes.get(i).is_some_and(u8::is_ascii_alphabetic) {
        i += 1;
    }
    Some(i)
}

/// The value and end of the quoted string at `start`.
fn string(source: &str, start: usize) -> Option<(String, usize)> {
    let quote = source.as_bytes()[start] as char;
    let mut text = String::new();
    let mut chars = source[start + 1..].char_indices();
    while let Some((offset, c)) = chars.next() {
        match c {
            '\n' => return None,
            '\\' => escape(&mut chars, &mut text)?,
            _ if c == quote => return Some((text, start + 1 + offset + 1)),
            _ => text.push(c),
        }
    }
    None
}

/// The value of a template literal at `start` (`None` when it has substitutions) and its end.
fn template(source: &str, start: usize) -> Option<(Option<String>, usize)> {
    let mut text = Some(String::new());
    let mut chars = source[start + 1..].char_indices().peekable();
    while let Some((offset, c)) = chars.next() {
        match c {
            '`' => return Some((text, start + 1 + offset + 1)),
            '\\' => {
                let mut ignored = String::new();
                escape(&mut chars, text.as_mut().unwrap_or(&mut ignored))?;
            }
            '$' if chars.peek().is_some_and(|&(_, c)| c == '{') => {
                chars.next();
                text = None;
                // Skip the substitution: braces, strings and nested templates.
                let mut depth = 1;
                while depth > 0 {
                    let (offset, c) = chars.next()?;
                    let at = start + 1 + offset;
                    match c {
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        '"' | '\'' => {
                            let (_, end) = string(source, at)?;
                            while chars.peek().is_some_and(|&(o, _)| start + 1 + o < end) {
                                chars.next();
                            }
                        }
                        '`' => {
                            let (_, end) = template(source, at)?;
                            while chars.peek().is_some_and(|&(o, _)| start + 1 + o < end) {
                                chars.next();
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {
                if let Some(text) = &mut text {
                    text.push(c);
                }
            }
        }
    }
    None
}

/// Reads one escape after a backslash into `text`.
fn escape(chars: &mut impl Iterator<Item = (usize, char)>, text: &mut String) -> Option<()> {
    let (_, c) = chars.next()?;
    let digits: String = match c {
        'x' => chars.take(2).map(|(_, c)| c).collect(),
        'u' => {
            let (_, first) = chars.next()?;
            if first == '{' {
                chars.map(|(_, c)| c).take_while(|&c| c != '}').collect()
            } else {
                std::iter::once(first)
                    .chain(chars.take(3).map(|(_, c)| c))
                    .collect()
            }
        }
        _ => {
            match c {
                'n' => text.push('\n'),
                't' => text.push('\t'),
                'r' => text.push('\r'),
                'b' => text.push('\u{8}'),
                'f' => text.push('\u{c}'),
                'v' => text.push('\u{b}'),
                '0' => text.push('\0'),
                '\n' => {}
                _ => text.push(c),
            }
            return Some(());
        }
    };
    text.push(char::from_u32(u32::from_str_radix(&digits, 16).ok()?)?);
    Some(())
}

// ---- Literal values --------------------------------------------------------------------------

/// A value of the definition as far as it is literal.
#[derive(Debug, Clone, PartialEq)]
enum Lit {
    Str(String),
    Num(f64),
    Bool(bool),
    Array(Vec<Node>),
    Object(Vec<(String, Node)>),
    /// `a.b(args)` with literal arguments, such as `setting.percent("Level", 35)`.
    Call(String, Vec<Node>),
    /// Anything else: a function, a reference, an expression.
    Code,
}

#[derive(Debug, Clone, PartialEq)]
struct Node {
    lit: Lit,
    pos: usize,
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl Parser<'_> {
    fn at(&self) -> usize {
        self.tokens.get(self.pos).map_or(usize::MAX, |t| t.pos)
    }

    fn kind(&self, offset: usize) -> Option<&Kind> {
        self.tokens.get(self.pos + offset).map(|t| &t.kind)
    }

    fn punct(&self, offset: usize, punct: &str) -> bool {
        matches!(self.kind(offset), Some(Kind::Punct(p)) if *p == punct)
    }

    fn ident(&self, offset: usize) -> Option<&str> {
        match self.kind(offset) {
            Some(Kind::Ident(name)) => Some(name),
            _ => None,
        }
    }

    /// True when the next token ends a value in an object, array or argument list.
    fn at_end_of_value(&self) -> bool {
        self.pos >= self.tokens.len() || [",", "}", "]", ")"].iter().any(|p| self.punct(0, p))
    }

    /// One value. A value that is not literal is skipped and read as [`Lit::Code`].
    fn value(&mut self) -> Lit {
        let start = self.pos;
        let lit = self.literal();
        // `as const` changes nothing the manifest sees.
        if self.ident(0) == Some("as") && self.ident(1) == Some("const") {
            self.pos += 2;
        }
        match lit {
            Some(lit) if self.at_end_of_value() => lit,
            _ => {
                self.pos = start;
                self.skip_expression();
                Lit::Code
            }
        }
    }

    /// A literal value, or `None` (position unspecified) when the value is something else.
    fn literal(&mut self) -> Option<Lit> {
        let lit = match self.kind(0)?.clone() {
            Kind::Str(text) => {
                self.pos += 1;
                Lit::Str(text)
            }
            Kind::Num(value) => {
                self.pos += 1;
                Lit::Num(value)
            }
            Kind::Punct("-") => match self.kind(1) {
                Some(&Kind::Num(value)) => {
                    self.pos += 2;
                    Lit::Num(-value)
                }
                _ => return None,
            },
            Kind::Ident(word) if word == "true" || word == "false" => {
                self.pos += 1;
                Lit::Bool(word == "true")
            }
            Kind::Punct("[") => {
                self.pos += 1;
                Lit::Array(self.elements("]")?)
            }
            Kind::Punct("{") => {
                self.pos += 1;
                Lit::Object(self.properties()?)
            }
            Kind::Ident(object) if self.punct(1, ".") && self.punct(3, "(") => {
                let callee = format!("{object}.{}", self.ident(2)?);
                self.pos += 4;
                Lit::Call(callee, self.elements(")")?)
            }
            _ => return None,
        };
        Some(lit)
    }

    /// Comma-separated values up to `close`, which it consumes.
    fn elements(&mut self, close: &str) -> Option<Vec<Node>> {
        let mut nodes = Vec::new();
        while !self.punct(0, close) {
            let pos = self.at();
            let lit = if self.punct(0, "...") {
                self.skip_expression();
                Lit::Code
            } else {
                self.value()
            };
            nodes.push(Node { lit, pos });
            if !self.punct(0, close) {
                self.comma()?;
            }
        }
        self.pos += 1;
        Some(nodes)
    }

    fn comma(&mut self) -> Option<()> {
        self.punct(0, ",").then(|| self.pos += 1)
    }

    /// The properties of an object literal up to `}`, which it consumes. A method, a spread and
    /// a shorthand property are [`Lit::Code`]; a spread has the key `...`.
    fn properties(&mut self) -> Option<Vec<(String, Node)>> {
        let mut properties = Vec::new();
        while !self.punct(0, "}") {
            let pos = self.at();
            if self.punct(0, "...") {
                self.skip_expression();
                properties.push((
                    "...".into(),
                    Node {
                        lit: Lit::Code,
                        pos,
                    },
                ));
            } else {
                // Method modifiers: `async run() {}`, `get x() {}`, `*gen() {}`.
                while self.punct(0, "*")
                    || (matches!(self.ident(0), Some("async" | "get" | "set"))
                        && !(self.at_end_of_value()
                            || [":", "(", ","].iter().any(|p| self.punct(1, p))))
                {
                    self.pos += 1;
                }
                let key = match self.kind(0)? {
                    Kind::Ident(name) | Kind::Str(name) => name.clone(),
                    Kind::Num(n) => n.to_string(),
                    _ => return None,
                };
                self.pos += 1;
                let lit = if self.punct(0, ":") {
                    self.pos += 1;
                    self.value()
                } else {
                    if self.punct(0, "(") || self.punct(0, "<") {
                        self.skip_method();
                    }
                    // A method, or shorthand `{ key }`.
                    Lit::Code
                };
                properties.push((key, Node { lit, pos }));
            }
            if !self.punct(0, "}") {
                self.comma()?;
            }
        }
        self.pos += 1;
        Some(properties)
    }

    /// Skips an expression up to the `,` or closing bracket that ends it.
    fn skip_expression(&mut self) {
        let mut depth = 0usize;
        while let Some(Token { kind, .. }) = self.tokens.get(self.pos) {
            match kind {
                Kind::Punct("(" | "[" | "{") => depth += 1,
                Kind::Punct(")" | "]" | "}" | ",") if depth == 0 => return,
                Kind::Punct(")" | "]" | "}") => depth -= 1,
                _ => {}
            }
            self.pos += 1;
        }
    }

    /// Skips a method after its name: type parameters, parameters, return type and body.
    fn skip_method(&mut self) {
        let tokens = self.tokens;
        // Up to the body: a `{` at depth 0 starts it, unless it follows a token after which a
        // type goes on (`: {`, `| {`, `=> {`), where it starts an object type.
        let mut depth = 0usize;
        let mut previous: Option<&Kind> = None;
        while let Some(Token { kind, .. }) = tokens.get(self.pos) {
            match kind {
                Kind::Punct("{")
                    if depth == 0
                        && !matches!(
                            previous,
                            Some(Kind::Punct(":" | "|" | "&" | "=>" | "," | "<" | "("))
                        ) =>
                {
                    break;
                }
                Kind::Punct("(" | "[" | "{" | "<") => depth += 1,
                Kind::Punct(")" | "]" | "}" | ">") => depth = depth.saturating_sub(1),
                _ => {}
            }
            previous = Some(kind);
            self.pos += 1;
        }
        self.pos += 1;
        let mut depth = 1usize;
        while depth > 0 {
            match tokens.get(self.pos).map(|t| &t.kind) {
                Some(Kind::Punct("(" | "[" | "{")) => depth += 1,
                Some(Kind::Punct(")" | "]" | "}")) => depth -= 1,
                None => return,
                _ => {}
            }
            self.pos += 1;
        }
    }
}

// ---- The manifest ----------------------------------------------------------------------------

type Failure = (usize, String);

const KEYS: [&str; 15] = [
    "id",
    "name",
    "version",
    "description",
    "permissions",
    "settings",
    "targets",
    "triggers",
    "commands",
    "setup",
    "on",
    "remote",
    "usb",
    "ble",
    "blocks",
];

fn compile(definition: &[(String, Node)]) -> Result<Value, Failure> {
    let object = Object::new("the definition", definition, 0)?;
    object.only(&KEYS)?;
    let mut manifest = Map::new();
    for key in ["id", "name", "version"] {
        manifest.insert(key.into(), object.string(key)?.into());
    }
    if object.get("description").is_some() {
        manifest.insert("description".into(), object.string("description")?.into());
    }
    manifest.insert("api".into(), API_VERSION.into());

    let mut capabilities: Vec<&str> = Vec::new();
    if let Some(node) = object.get("permissions") {
        let Lit::Array(items) = &node.lit else {
            return Err((
                node.pos,
                "permissions: write a literal array of strings".into(),
            ));
        };
        for item in items {
            let Lit::Str(permission) = &item.lit else {
                return Err((item.pos, "permissions: write each one as a string".into()));
            };
            let capability = PERMISSIONS
                .iter()
                .find(|(p, _)| p == permission)
                .map(|(_, c)| *c)
                .ok_or_else(|| {
                    (
                        item.pos,
                        format!("permissions: {permission:?} is not a permission"),
                    )
                })?;
            if capabilities.contains(&capability) {
                return Err((
                    item.pos,
                    format!("permissions: {permission:?} is listed twice"),
                ));
            }
            capabilities.push(capability);
        }
    }

    let settings = entries(&object, "settings")?
        .iter()
        .map(|(key, node)| compile_setting(key, node))
        .collect::<Result<Vec<_>, _>>()?;
    let targets = entries(&object, "targets")?
        .iter()
        .map(|(id, node)| {
            let (kind, args) = call(node, "target", &format!("targets.{id}"))?;
            let [label] = args else {
                return Err((node.pos, format!("targets.{id}: target.{kind} takes one label")));
            };
            Ok(json!({ "id": id, "label": label_of(label, &format!("targets.{id}"))?, "kind": kind }))
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    let triggers = entries(&object, "triggers")?;
    let mut declarations = Vec::new();
    for (id, node) in triggers {
        let trigger = Object::of(&format!("triggers.{id}"), node)?;
        trigger.only(&["label"])?;
        declarations.push(json!({"id":id,"label":trigger.string("label")?}));
    }
    let commands = entries(&object, "commands")?
        .iter()
        .map(|(id, node)| {
            let command = Object::of(&format!("commands.{id}"), node)?;
            command.only(&["label", "run"])?;
            command.require("run")?;
            Ok(json!({ "id": id, "label": command.string("label")? }))
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    let blocks = entries(&object, "blocks")?
        .iter()
        .map(|(id, node)| compile_block(id, node))
        .collect::<Result<Vec<_>, _>>()?;

    if !triggers.is_empty() {
        capabilities.push(TRIGGERS_CAPABILITY);
        manifest.insert("triggers".into(), declarations.into());
    }
    manifest.insert("capabilities".into(), json!(capabilities));
    manifest.insert("settings".into(), settings.into());
    manifest.insert("commands".into(), commands.into());
    if !targets.is_empty() {
        manifest.insert("targets".into(), targets.into());
    }
    if !blocks.is_empty() {
        manifest.insert("blocks".into(), blocks.into());
    }
    if let Some(node) = object.get("remote") {
        let remote = Object::of("remote", node)?;
        remote.only(&["title", "request"])?;
        remote.require("request")?;
        manifest.insert("remote".into(), json!({ "title": remote.string("title")? }));
    }
    for key in ["usb", "ble"] {
        if let Some(node) = object.get(key) {
            let handler = Object::of(key, node)?;
            handler.only(&["request"])?;
            handler.require("request")?;
        }
    }
    Ok(Value::Object(manifest))
}

fn compile_setting(key: &str, node: &Node) -> Result<Value, Failure> {
    let path = format!("settings.{key}");
    let (kind, args) = call(node, "setting", &path)?;
    let int = |node: &Node, min: f64, max: f64| match node.lit {
        Lit::Num(n) if n.fract() == 0.0 && (min..=max).contains(&n) => Ok(n as i64),
        _ => Err((
            node.pos,
            format!("{path}: write a whole number from {min} to {max}"),
        )),
    };
    let (label, rest) = args
        .split_first()
        .ok_or_else(|| (node.pos, format!("{path}: the first argument is the label")))?;
    let label = label_of(label, &path)?;
    let spec = match (kind, rest) {
        ("percent", [initial]) => {
            json!({ "kind": "number", "min": 0, "max": 100, "default": int(initial, 0.0, 100.0)? })
        }
        ("number", [initial, range]) => {
            let range = Object::of(&format!("{path} range"), range)?;
            range.only(&["min", "max"])?;
            let bound = |key: &str| int(range.require(key)?, -1e15, 1e15);
            let (min, max) = (bound("min")?, bound("max")?);
            json!({ "kind": "number", "min": min, "max": max,
                    "default": int(initial, min as f64, max as f64)? })
        }
        (
            "toggle",
            [
                Node {
                    lit: Lit::Bool(initial),
                    ..
                },
            ],
        ) => {
            json!({ "kind": "toggle", "default": initial })
        }
        (
            "choice",
            [
                initial,
                Node {
                    lit: Lit::Array(options),
                    pos,
                },
            ],
        ) => {
            let options = options
                .iter()
                .map(|option| {
                    let option = Object::of(&format!("{path} option"), option)?;
                    option.only(&["value", "label"])?;
                    let value = option.get("value").and_then(scalar).ok_or_else(|| {
                        (
                            option.pos,
                            format!(
                                "{path}: an option value is a literal string, number or boolean"
                            ),
                        )
                    })?;
                    Ok(json!({ "value": value, "label": option.string("label")? }))
                })
                .collect::<Result<Vec<_>, Failure>>()?;
            let initial_value = scalar(initial).ok_or_else(|| {
                (
                    initial.pos,
                    format!("{path}: the initial value is a literal"),
                )
            })?;
            let default = options
                .iter()
                .position(|o| o["value"] == initial_value)
                .ok_or_else(|| (*pos, format!("{path}: the initial value is not an option")))?;
            json!({ "kind": "choice", "options": options, "default": default })
        }
        (
            "scene",
            [
                Node {
                    lit: Lit::Str(initial),
                    pos,
                },
            ],
        ) => {
            let default = SCENES
                .iter()
                .position(|s| s == initial)
                .ok_or_else(|| (*pos, format!("{path}: the scene is \"A\" to \"H\"")))?;
            let options: Vec<Value> = SCENES
                .iter()
                .map(|s| json!({ "value": s, "label": format!("Scene {s}") }))
                .collect();
            json!({ "kind": "choice", "options": options, "default": default })
        }
        ("midiChannel", [initial]) => {
            let channel = int(initial, 1.0, 16.0)?;
            let options: Vec<Value> = (1..=16)
                .map(|c| json!({ "value": c, "label": format!("Channel {c}") }))
                .collect();
            json!({ "kind": "choice", "options": options, "default": channel - 1 })
        }
        _ => {
            return Err((
                node.pos,
                format!("{path}: setting.{kind} with these arguments is not a setting"),
            ));
        }
    };
    let mut spec = spec;
    spec["key"] = key.into();
    spec["label"] = label.into();
    Ok(spec)
}

fn compile_block(id: &str, node: &Node) -> Result<Value, Failure> {
    let path = format!("blocks.{id}");
    let block = Object::of(&path, node)?;
    block.only(&["name", "category", "asset", "build"])?;
    block.require("build")?;
    let asset = Object::of(&format!("{path}.asset"), block.require("asset")?)?;
    asset.only(&["label", "extensions"])?;
    let extensions = match &asset.require("extensions")?.lit {
        Lit::Array(items) => items
            .iter()
            .map(|item| match &item.lit {
                Lit::Str(s) => Ok(s.clone()),
                _ => Err((item.pos, format!("{path}.asset.extensions: write strings"))),
            })
            .collect::<Result<Vec<_>, _>>()?,
        _ => {
            return Err((
                asset.pos,
                format!("{path}.asset.extensions: write a literal array"),
            ));
        }
    };
    Ok(json!({
        "id": id,
        "name": block.string("name")?,
        "category": block.string("category")?,
        "generated": true,
        "asset": { "label": asset.string("label")?, "extensions": extensions },
    }))
}

/// `namespace.kind(args)`: the kind and the arguments.
fn call<'a>(node: &'a Node, namespace: &str, path: &str) -> Result<(&'a str, &'a [Node]), Failure> {
    match &node.lit {
        Lit::Call(callee, args) => match callee.split_once('.') {
            Some((ns, kind)) if ns == namespace => Ok((kind, args)),
            _ => Err((node.pos, format!("{path}: write {namespace}.<kind>(...)"))),
        },
        _ => Err((
            node.pos,
            format!("{path}: write {namespace}.<kind>(...) with literal arguments"),
        )),
    }
}

fn label_of(node: &Node, path: &str) -> Result<String, Failure> {
    match &node.lit {
        Lit::Str(label) => Ok(label.clone()),
        _ => Err((node.pos, format!("{path}: the label is a literal string"))),
    }
}

fn scalar(node: &Node) -> Option<Value> {
    match &node.lit {
        Lit::Str(s) => Some(s.clone().into()),
        Lit::Num(n) if n.fract() == 0.0 => Some((*n as i64).into()),
        Lit::Num(n) => serde_json::Number::from_f64(*n).map(Value::Number),
        Lit::Bool(b) => Some((*b).into()),
        _ => None,
    }
}

/// The entries of the object literal at `key`, in source order; none when it is absent.
fn entries<'a>(object: &Object<'a>, key: &str) -> Result<&'a [(String, Node)], Failure> {
    match object.get(key) {
        None => Ok(&[]),
        Some(node) => Ok(Object::of(key, node)?.properties),
    }
}

/// An object literal of the definition, with the path its errors name.
struct Object<'a> {
    path: String,
    pos: usize,
    properties: &'a [(String, Node)],
}

impl<'a> Object<'a> {
    fn of(path: &str, node: &'a Node) -> Result<Self, Failure> {
        match &node.lit {
            Lit::Object(properties) => Self::new(path, properties, node.pos),
            _ => Err((node.pos, format!("{path}: write an object literal"))),
        }
    }

    fn new(path: &str, properties: &'a [(String, Node)], pos: usize) -> Result<Self, Failure> {
        let mut seen: Vec<&str> = Vec::new();
        for (key, node) in properties {
            if key == "..." {
                return Err((
                    node.pos,
                    format!("{path}: a spread hides keys; write them out"),
                ));
            }
            if seen.contains(&key.as_str()) {
                return Err((node.pos, format!("{path}: {key} is declared twice")));
            }
            seen.push(key);
        }
        Ok(Self {
            path: path.into(),
            pos,
            properties,
        })
    }

    fn get(&self, key: &str) -> Option<&'a Node> {
        self.properties
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, n)| n)
    }

    fn only(&self, keys: &[&str]) -> Result<(), Failure> {
        match self
            .properties
            .iter()
            .find(|(k, _)| !keys.contains(&k.as_str()))
        {
            Some((key, node)) => Err((node.pos, format!("{}: unknown key {key}", self.path))),
            None => Ok(()),
        }
    }

    fn require(&self, key: &str) -> Result<&'a Node, Failure> {
        self.get(key)
            .ok_or_else(|| (self.pos, format!("{}: {key} is missing", self.path)))
    }

    fn string(&self, key: &str) -> Result<String, Failure> {
        match self.require(key)? {
            Node {
                lit: Lit::Str(s), ..
            } => Ok(s.clone()),
            node => Err((
                node.pos,
                format!("{}.{key}: write a literal string", self.path),
            )),
        }
    }
}
