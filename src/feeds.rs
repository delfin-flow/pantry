//! `pantry feeds audit` — declarative third-party apt feed registry (read-only).
//!
//! Feed definitions live in `feeds/<id>.toml` (embedded into the binary as a
//! fallback, or discovered from the working tree / `PANTRY_FEEDS_DIR`). Audit
//! compares the declared feeds with the apt sources present under
//! `/etc/apt/sources.list.d` and the fingerprints of the referenced key files.
//!
//! Nothing here writes files, invokes sudo, uses the network, or resolves
//! packages. `feeds audit` exits 0 on a successful report and 1 when the feed
//! registry cannot be loaded.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::pgp;

const APT_SOURCES_DIR: &str = "/etc/apt/sources.list.d";
const APT_SOURCES_LIST: &str = "/etc/apt/sources.list";
const APT_TRUSTED_KEYRING: &str = "/etc/apt/trusted.gpg";
const APT_TRUSTED_KEYRING_DIR: &str = "/etc/apt/trusted.gpg.d";
const PANTRY_KEYRING_DIR: &str = "/etc/apt/keyrings";

/// A reviewed `feeds/<id>.toml` definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedDef {
    pub id: String,
    pub name: String,
    pub uri: String,
    pub suites: Vec<String>,
    pub components: Vec<String>,
    pub archs: Vec<String>,
    pub paid: bool,
    pub fingerprints: Vec<String>,
    pub key: String,
    /// Package names to suggest installing after the feed is applied
    /// (optional; shown in the dry-run's next-steps block).
    pub packages: Vec<String>,
}

impl FeedDef {
    pub fn parse(text: &str) -> Result<Self, String> {
        let table = parse_toml_subset(text)?;
        for key in table.keys() {
            if !matches!(
                key.as_str(),
                "id" | "name"
                    | "uri"
                    | "suites"
                    | "components"
                    | "archs"
                    | "paid"
                    | "fingerprints"
                    | "key"
                    | "packages"
            ) {
                return Err(format!("unknown field '{key}'"));
            }
        }

        let id = required_string(&table, "id")?;
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(format!(
                "invalid feed id '{id}' (use letters, digits, '-' or '_')"
            ));
        }
        let name = optional_string(&table, "name")?
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| id.clone());
        let uri = required_string(&table, "uri")?;
        if uri.is_empty()
            || uri.chars().any(|c| c.is_whitespace())
            || !(uri.starts_with("http://") || uri.starts_with("https://"))
        {
            return Err(format!("feed '{id}': invalid uri '{uri}'"));
        }
        let suites = required_string_array(&table, "suites", &id, false)?;
        // Flat repositories (e.g. `Suites: apt/stable/`) have no components, and
        // repositories that omit `Architectures` are not architecture-restricted.
        let components = required_string_array(&table, "components", &id, true)?;
        let archs = required_string_array(&table, "archs", &id, true)?;
        let paid = match table.get("paid") {
            None => false,
            Some(Value::Bool(value)) => *value,
            Some(_) => return Err(format!("feed '{id}': field 'paid' must be a boolean")),
        };
        let raw_fingerprints = string_array(&table, "fingerprints", &id, true, false)?;
        let mut fingerprints = Vec::new();
        for raw in raw_fingerprints {
            let normalized = normalize_fingerprint(&raw)
                .map_err(|err| format!("feed '{id}': bad fingerprint '{raw}': {err}"))?;
            if !fingerprints.contains(&normalized) {
                fingerprints.push(normalized);
            }
        }
        let key = required_string(&table, "key")?;
        let packages = match table.get("packages") {
            None => Vec::new(),
            Some(_) => string_array(&table, "packages", &id, false, false)?,
        };
        if key.trim().is_empty() {
            return Err(format!("feed '{id}': field 'key' is empty"));
        }

        let key_fingerprints = pgp::fingerprints(key.as_bytes())
            .map_err(|err| format!("feed '{id}': invalid key material: {err}"))?;
        let missing: Vec<&String> = fingerprints
            .iter()
            .filter(|declared| !key_fingerprints.iter().any(|found| found == *declared))
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "feed '{id}': declared fingerprint(s) {} are not present in the committed key material (found {})",
                missing
                    .iter()
                    .map(|fp| fp.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                key_fingerprints.join(", ")
            ));
        }

        Ok(FeedDef {
            id,
            name,
            uri,
            suites,
            components,
            archs,
            paid,
            fingerprints,
            key,
            packages,
        })
    }
}

fn normalize_fingerprint(raw: &str) -> Result<String, String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ':' && *c != '-')
        .collect();
    if cleaned.len() != 40 || !cleaned.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("expected 40 hex characters".into());
    }
    Ok(cleaned.to_ascii_uppercase())
}

fn required_string(table: &BTreeMap<String, Value>, field: &str) -> Result<String, String> {
    match table.get(field) {
        Some(Value::Str(value)) => Ok(value.clone()),
        Some(_) => Err(format!("field '{field}' must be a string")),
        None => Err(format!("missing required field '{field}'")),
    }
}

fn optional_string(table: &BTreeMap<String, Value>, field: &str) -> Result<Option<String>, String> {
    match table.get(field) {
        Some(Value::Str(value)) => Ok(Some(value.clone())),
        Some(_) => Err(format!("field '{field}' must be a string")),
        None => Ok(None),
    }
}

fn required_string_array(
    table: &BTreeMap<String, Value>,
    field: &str,
    id: &str,
    allow_empty: bool,
) -> Result<Vec<String>, String> {
    string_array(table, field, id, false, allow_empty)
}

fn string_array(
    table: &BTreeMap<String, Value>,
    field: &str,
    id: &str,
    allow_whitespace: bool,
    allow_empty: bool,
) -> Result<Vec<String>, String> {
    let items = match table.get(field) {
        Some(Value::Array(items)) => items,
        Some(_) => return Err(format!("feed '{id}': field '{field}' must be an array")),
        None => return Err(format!("feed '{id}': missing required field '{field}'")),
    };
    let mut out = Vec::new();
    for item in items {
        match item {
            Value::Str(value) => {
                if value.is_empty()
                    || (!allow_whitespace && value.chars().any(|c| c.is_whitespace()))
                {
                    return Err(format!(
                        "feed '{id}': field '{field}' contains an empty or whitespace value"
                    ));
                }
                out.push(value.clone());
            }
            _ => return Err(format!("feed '{id}': field '{field}' must contain strings")),
        }
    }
    if out.is_empty() && !allow_empty {
        return Err(format!("feed '{id}': field '{field}' must not be empty"));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Tiny TOML subset parser
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Str(String),
    Bool(bool),
    Array(Vec<Value>),
}

struct TomlParser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> TomlParser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_trivia(&mut self) {
        loop {
            while let Some(b) = self.peek() {
                if b.is_ascii_whitespace() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.peek() == Some(b'#') {
                while let Some(b) = self.peek() {
                    if b == b'\n' {
                        break;
                    }
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    fn skip_inline_ws(&mut self) {
        while let Some(b) = self.peek() {
            if b == b' ' || b == b'\t' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_key(&mut self) -> Result<String, String> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(format!("expected a key at byte {}", self.pos));
        }
        Ok(self.text[start..self.pos].to_string())
    }

    fn parse_value(&mut self) -> Result<Value, String> {
        self.skip_inline_ws();
        match self.peek() {
            Some(b'\'') => {
                if self.bytes[self.pos..].starts_with(b"'''") {
                    self.parse_multiline_literal()
                } else {
                    self.parse_literal()
                }
            }
            Some(b'"') => {
                if self.bytes[self.pos..].starts_with(b"\"\"\"") {
                    self.parse_multiline_basic()
                } else {
                    self.parse_basic()
                }
            }
            Some(b'[') => self.parse_array(),
            Some(_) => {
                let start = self.pos;
                while let Some(b) = self.peek() {
                    if b.is_ascii_whitespace() || b == b'#' || b == b',' || b == b']' {
                        break;
                    }
                    self.pos += 1;
                }
                let token = &self.text[start..self.pos];
                match token {
                    "true" => Ok(Value::Bool(true)),
                    "false" => Ok(Value::Bool(false)),
                    "" => Err("expected a value".into()),
                    other => Err(format!("unsupported TOML value '{other}'")),
                }
            }
            None => Err("expected a value".into()),
        }
    }

    fn parse_literal(&mut self) -> Result<Value, String> {
        self.pos += 1;
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b == b'\'' {
                let value = self.text[start..self.pos].to_string();
                self.pos += 1;
                return Ok(Value::Str(value));
            }
            if b == b'\n' {
                return Err("newline in single-line literal string".into());
            }
            self.pos += 1;
        }
        Err("unterminated literal string".into())
    }

    fn parse_multiline_literal(&mut self) -> Result<Value, String> {
        self.pos += 3;
        if self.peek() == Some(b'\r') && self.bytes.get(self.pos + 1) == Some(&b'\n') {
            self.pos += 2;
        } else if self.peek() == Some(b'\n') {
            self.pos += 1;
        }
        let start = self.pos;
        while self.pos < self.bytes.len() {
            if self.bytes[self.pos..].starts_with(b"'''") {
                let value = self.text[start..self.pos].to_string();
                self.pos += 3;
                return Ok(Value::Str(value));
            }
            self.pos += 1;
        }
        Err("unterminated multiline literal string".into())
    }

    fn parse_basic(&mut self) -> Result<Value, String> {
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let Some(ch) = self.text[self.pos..].chars().next() else {
                return Err("unterminated string".into());
            };
            self.pos += ch.len_utf8();
            match ch {
                '"' => return Ok(Value::Str(out)),
                '\n' => return Err("newline in single-line string".into()),
                '\\' => out.push(self.parse_escape()?),
                other => out.push(other),
            }
        }
        Err("unterminated string".into())
    }

    fn parse_multiline_basic(&mut self) -> Result<Value, String> {
        self.pos += 3;
        if self.peek() == Some(b'\r') && self.bytes.get(self.pos + 1) == Some(&b'\n') {
            self.pos += 2;
        } else if self.peek() == Some(b'\n') {
            self.pos += 1;
        }
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            if self.bytes[self.pos..].starts_with(b"\"\"\"") {
                self.pos += 3;
                return Ok(Value::Str(out));
            }
            let Some(ch) = self.text[self.pos..].chars().next() else {
                return Err("unterminated multiline string".into());
            };
            self.pos += ch.len_utf8();
            match ch {
                '\\' => {
                    // line-ending backslash trims whitespace
                    let mut probe = self.pos;
                    while probe < self.bytes.len()
                        && (self.bytes[probe] == b' ' || self.bytes[probe] == b'\t')
                    {
                        probe += 1;
                    }
                    if probe < self.bytes.len()
                        && (self.bytes[probe] == b'\n' || self.bytes[probe] == b'\r')
                    {
                        self.pos = probe;
                        while let Some(b) = self.peek() {
                            if b.is_ascii_whitespace() {
                                self.pos += 1;
                            } else {
                                break;
                            }
                        }
                    } else {
                        out.push(self.parse_escape()?);
                    }
                }
                other => out.push(other),
            }
        }
        Err("unterminated multiline string".into())
    }

    fn parse_escape(&mut self) -> Result<char, String> {
        let ch = self
            .text
            .get(self.pos..)
            .and_then(|rest| rest.chars().next())
            .ok_or_else(|| "unterminated escape".to_string())?;
        self.pos += ch.len_utf8();
        match ch {
            'b' => Ok('\u{0008}'),
            't' => Ok('\t'),
            'n' => Ok('\n'),
            'f' => Ok('\u{000c}'),
            'r' => Ok('\r'),
            '"' => Ok('"'),
            '\\' => Ok('\\'),
            other => Err(format!("unsupported escape '\\{other}'")),
        }
    }

    fn parse_array(&mut self) -> Result<Value, String> {
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_trivia();
            if self.peek() == Some(b']') {
                self.pos += 1;
                break;
            }
            if self.eof() {
                return Err("unterminated array".into());
            }
            items.push(self.parse_value()?);
            self.skip_trivia();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err("expected ',' or ']' in array".into()),
            }
        }
        Ok(Value::Array(items))
    }
}

fn parse_toml_subset(text: &str) -> Result<BTreeMap<String, Value>, String> {
    let mut parser = TomlParser::new(text);
    let mut map = BTreeMap::new();

    loop {
        parser.skip_trivia();
        if parser.eof() {
            break;
        }
        if parser.peek() == Some(b'[') {
            return Err("table headers are not supported in feed definitions".into());
        }
        let key = parser.parse_key()?;
        parser.skip_inline_ws();
        if parser.peek() != Some(b'=') {
            return Err(format!("expected '=' after key '{key}'"));
        }
        parser.pos += 1;
        let value = parser.parse_value()?;
        parser.skip_inline_ws();
        if parser.peek() == Some(b'#') {
            while let Some(b) = parser.peek() {
                if b == b'\n' {
                    break;
                }
                parser.pos += 1;
            }
        }
        if let Some(b) = parser.peek() {
            if b != b'\n' && b != b'\r' {
                return Err(format!("unexpected trailing characters after '{key}'"));
            }
            parser.pos += 1;
            if b == b'\r' && parser.peek() == Some(b'\n') {
                parser.pos += 1;
            }
        }
        if map.insert(key.clone(), value).is_some() {
            return Err(format!("duplicate key '{key}'"));
        }
    }

    Ok(map)
}

// ---------------------------------------------------------------------------
// Feed definition loading
// ---------------------------------------------------------------------------

pub fn load_definitions() -> Result<Vec<FeedDef>, String> {
    if let Ok(dir) = std::env::var("PANTRY_FEEDS_DIR") {
        if !dir.trim().is_empty() {
            return load_dir(Path::new(&dir));
        }
    }
    if let Some(dir) = discover_feeds_dir() {
        return load_dir(&dir);
    }
    load_embedded()
}

fn discover_feeds_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors() {
            candidates.push(ancestor.join("feeds"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for ancestor in dir.ancestors().take(5) {
                candidates.push(ancestor.join("feeds"));
            }
        }
    }
    candidates
        .into_iter()
        .find(|dir| dir.is_dir() && dir_has_toml(dir))
}

fn dir_has_toml(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .any(|entry| entry.path().extension().and_then(|e| e.to_str()) == Some("toml"))
        })
        .unwrap_or(false)
}

fn load_dir(dir: &Path) -> Result<Vec<FeedDef>, String> {
    let entries = fs::read_dir(dir)
        .map_err(|err| format!("cannot read feed definitions in {}: {err}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("toml"))
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err(format!("no feeds/*.toml definitions in {}", dir.display()));
    }

    let mut defs = Vec::new();
    for path in paths {
        let text = fs::read_to_string(&path).map_err(|err| format!("{}: {err}", path.display()))?;
        let def = FeedDef::parse(&text).map_err(|err| format!("{}: {err}", path.display()))?;
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
            if stem != def.id {
                return Err(format!(
                    "{}: id '{}' does not match filename stem '{stem}'",
                    path.display(),
                    def.id
                ));
            }
        }
        if defs.iter().any(|existing: &FeedDef| existing.id == def.id) {
            return Err(format!(
                "{}: duplicate feed id '{}'",
                path.display(),
                def.id
            ));
        }
        defs.push(def);
    }
    defs.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(defs)
}

fn load_embedded() -> Result<Vec<FeedDef>, String> {
    let mut defs = Vec::new();
    for (name, text) in [
        ("charm", include_str!("../feeds/charm.toml")),
        (
            "claude-desktop",
            include_str!("../feeds/claude-desktop.toml"),
        ),
        ("cloudflared", include_str!("../feeds/cloudflared.toml")),
        ("codelite", include_str!("../feeds/codelite.toml")),
        ("dbeaver", include_str!("../feeds/dbeaver.toml")),
        ("docker", include_str!("../feeds/docker.toml")),
        ("google-chrome", include_str!("../feeds/google-chrome.toml")),
        (
            "microsoft-edge",
            include_str!("../feeds/microsoft-edge.toml"),
        ),
        ("sublime-text", include_str!("../feeds/sublime-text.toml")),
        ("vscode", include_str!("../feeds/vscode.toml")),
    ] {
        defs.push(
            FeedDef::parse(text)
                .map_err(|err| format!("embedded feeds/{name}.toml: {err}"))?,
        );
    }
    defs.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(defs)
}

// ---------------------------------------------------------------------------
// Apt sources parsing (read-only)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceStanza {
    pub file: String,
    pub uris: Vec<String>,
    pub enabled: bool,
    pub signed_by: Vec<String>,
}

fn field_value<'a>(fields: &'a [(String, String)], name: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn parse_deb822(content: &str, file: &str) -> Vec<SourceStanza> {
    let mut stanzas = Vec::new();
    let mut fields: Vec<(String, String)> = Vec::new();

    for raw in content.lines().chain(std::iter::once("")) {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() {
            if !fields.is_empty() {
                if let Some(stanza) = build_deb822_stanza(&fields, file) {
                    stanzas.push(stanza);
                }
                fields.clear();
            }
            continue;
        }
        if line.trim_start().starts_with('#') {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(last) = fields.last_mut() {
                last.1.push(' ');
                last.1.push_str(line.trim());
            }
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            fields.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    stanzas
}

fn build_deb822_stanza(fields: &[(String, String)], file: &str) -> Option<SourceStanza> {
    let uris: Vec<String> = field_value(fields, "uris")
        .map(|value| value.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default();
    if uris.is_empty() {
        return None;
    }
    let enabled = match field_value(fields, "enabled") {
        Some(value) => !value.eq_ignore_ascii_case("no") && !value.eq_ignore_ascii_case("false"),
        None => true,
    };
    let signed_by = field_value(fields, "signed-by")
        .map(parse_signed_by)
        .unwrap_or_default();
    Some(SourceStanza {
        file: file.to_string(),
        uris,
        enabled,
        signed_by,
    })
}

fn parse_signed_by(value: &str) -> Vec<String> {
    if value.contains("BEGIN PGP") {
        // Inline armored key in Signed-By: not a file path.
        return Vec::new();
    }
    let mut paths = Vec::new();
    for token in value.split_whitespace() {
        if token.contains('/') && !paths.iter().any(|p| p == token) {
            paths.push(token.to_string());
        }
    }
    paths
}

fn parse_one_line(content: &str, file: &str) -> Vec<SourceStanza> {
    let mut stanzas = Vec::new();
    for raw in content.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }
        if tokens[0] != "deb" && tokens[0] != "deb-src" {
            continue;
        }
        let mut idx = 1;
        let mut signed_by = Vec::new();
        if idx < tokens.len() && tokens[idx].starts_with('[') {
            let mut option_text = String::new();
            while idx < tokens.len() {
                let token = tokens[idx];
                idx += 1;
                let stripped = token.strip_prefix('[').unwrap_or(token);
                let stripped = stripped.strip_suffix(']').unwrap_or(stripped);
                option_text.push_str(stripped);
                option_text.push(' ');
                if token.ends_with(']') {
                    break;
                }
            }
            for option in option_text.split_whitespace() {
                if let Some((key, value)) = option.split_once('=') {
                    if key.eq_ignore_ascii_case("signed-by")
                        && value.contains('/')
                        && !signed_by.iter().any(|p| p == value)
                    {
                        signed_by.push(value.to_string());
                    }
                }
            }
        }
        if idx >= tokens.len() {
            continue;
        }
        let uri = tokens[idx].to_string();
        idx += 1;
        if idx >= tokens.len() {
            // must still have a suite
            continue;
        }
        stanzas.push(SourceStanza {
            file: file.to_string(),
            uris: vec![uri],
            enabled: true,
            signed_by,
        });
    }
    stanzas
}

fn scan_sources(dir: &Path) -> Vec<SourceStanza> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let is_sources = name.ends_with(".sources");
        let is_list = name.ends_with(".list");
        if !is_sources && !is_list {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let label = path.display().to_string();
        if is_sources {
            out.extend(parse_deb822(&content, &label));
        } else {
            out.extend(parse_one_line(&content, &label));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Write path: `apply` / `remove` (scoped, backed up, revertible)
// ---------------------------------------------------------------------------

fn valid_feed_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub(crate) fn managed_sources_path(sources_dir: &Path, id: &str) -> PathBuf {
    sources_dir.join(format!("pantry-{id}.sources"))
}

pub(crate) fn managed_key_path(keyring_dir: &Path, id: &str) -> PathBuf {
    keyring_dir.join(format!("pantry-{id}.asc"))
}

pub(crate) fn managed_paths(
    sources_dir: &Path,
    keyring_dir: &Path,
    id: &str,
) -> [PathBuf; 2] {
    [
        managed_sources_path(sources_dir, id),
        managed_key_path(keyring_dir, id),
    ]
}

/// Render the deb822 source file for a feed. `Signed-By` always points at the
/// pantry-scoped key file written alongside it, never a global keyring.
pub(crate) fn render_sources(feed: &FeedDef, key_path: &Path) -> String {
    let mut out = format!(
        "Types: deb\nURIs: {}\nSuites: {}\n",
        feed.uri,
        feed.suites.join(" ")
    );
    if !feed.components.is_empty() {
        out.push_str(&format!("Components: {}\n", feed.components.join(" ")));
    }
    if !feed.archs.is_empty() {
        out.push_str(&format!("Architectures: {}\n", feed.archs.join(" ")));
    }
    out.push_str(&format!("Signed-By: {}\n", key_path.display()));
    out
}

fn key_file_content(key: &str) -> String {
    if key.ends_with('\n') {
        key.to_string()
    } else {
        format!("{key}\n")
    }
}

/// All source stanzas currently configured on the host: every file in
/// `/etc/apt/sources.list.d/` plus `/etc/apt/sources.list`.
fn current_source_stanzas(sources_dir: &Path, sources_list: &Path) -> Vec<SourceStanza> {
    let mut stanzas = scan_sources(sources_dir);
    if let Ok(content) = fs::read_to_string(sources_list) {
        stanzas.extend(parse_one_line(&content, &sources_list.display().to_string()));
    }
    stanzas
}

/// Existing sources whose URI matches a declared feed but whose file is not
/// `pantry-<id>.sources` (e.g. Docker's vendor-configured `docker.sources`).
pub(crate) fn unmanaged_conflicts(
    feed: &FeedDef,
    sources_dir: &Path,
    sources_list: &Path,
) -> Vec<SourceStanza> {
    let stanzas = current_source_stanzas(sources_dir, sources_list);
    let pantry_name = format!("pantry-{}.sources", feed.id);
    let feed_uri = normalize_uri(&feed.uri);
    stanzas
        .into_iter()
        .filter(|stanza| {
            let same_uri = stanza
                .uris
                .iter()
                .any(|uri| normalize_uri(uri) == feed_uri);
            let managed_name = Path::new(&stanza.file)
                .file_name()
                .and_then(|name| name.to_str())
                .map(|name| name == pantry_name)
                .unwrap_or(false);
            same_uri && !managed_name
        })
        .collect()
}

/// Ready-to-run removal command for each unmanaged conflict blocking `feeds apply`.
/// The source file goes; a key the source names via `Signed-By` is added when no other
/// source references it; a source authenticated by the global trusted keyring gets the
/// keyring files whose keys all belong to this feed's declared anchors. Never offers to
/// delete `/etc/apt/sources.list` itself — that file is shared, so the line is an edit.
fn conflict_removal_lines(
    feed: &FeedDef,
    conflicts: &[SourceStanza],
    all: &[SourceStanza],
    trusted_keyrings: &[String],
    read_key: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Vec<String> {
    conflicts
        .iter()
        .map(|conflict| {
            if conflict.file == APT_SOURCES_LIST {
                return format!(
                    "  edit {} — remove the matching '{}' line",
                    shell_quote(&conflict.file),
                    normalize_uri(&feed.uri)
                );
            }
            let mut parts: Vec<String> = vec![shell_quote(&conflict.file)];
            if conflict.signed_by.is_empty() {
                for path in trusted_keyrings {
                    if path == APT_TRUSTED_KEYRING {
                        continue;
                    }
                    let Some(bytes) = read_key(path) else { continue };
                    let Ok(found) = pgp::fingerprints(&bytes) else { continue };
                    let all_ours = !found.is_empty()
                        && found.iter().all(|fingerprint| {
                            feed.fingerprints
                                .iter()
                                .any(|declared| declared.eq_ignore_ascii_case(fingerprint))
                        });
                    let quoted = shell_quote(path);
                    if all_ours && !parts.contains(&quoted) {
                        parts.push(quoted);
                    }
                }
            } else {
                for key in &conflict.signed_by {
                    let shared = all.iter().any(|stanza| {
                        stanza.file != conflict.file && stanza.signed_by.contains(key)
                    });
                    let quoted = shell_quote(key);
                    if !shared && !parts.contains(&quoted) {
                        parts.push(quoted);
                    }
                }
            }
            format!("  sudo rm -f {}", parts.join(" "))
        })
        .collect()
}

fn backup_root() -> PathBuf {
    if let Ok(dir) = std::env::var("PANTRY_BACKUP_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    default_backup_root(stamp)
}

fn default_backup_root(stamp: u64) -> PathBuf {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    PathBuf::from(format!(
        "/var/backups/pantry/feeds-{stamp}-{}-{sequence}",
        std::process::id()
    ))
}

#[derive(Debug, Default)]
pub(crate) struct Backups {
    pub root: Option<PathBuf>,
    pub entries: Vec<(PathBuf, PathBuf)>,
}

impl Backups {
    fn empty() -> Self {
        Self::default()
    }
}

/// Copy any existing target files into `root` (mirroring their absolute path)
/// and write a `MANIFEST.txt`. Returns an empty record when nothing existed.
fn backup_files(paths: &[PathBuf], root: &Path) -> Result<Backups, String> {
    let mut entries = Vec::new();
    for original in paths {
        if !original.exists() {
            continue;
        }
        let relative = original.strip_prefix("/").unwrap_or(original.as_path());
        let destination = root.join(relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("cannot create backup dir {}: {err}", parent.display()))?;
        }
        fs::copy(original, &destination).map_err(|err| {
            format!(
                "cannot back up {} to {}: {err}",
                original.display(),
                destination.display()
            )
        })?;
        entries.push((original.clone(), destination));
    }
    if entries.is_empty() {
        return Ok(Backups::empty());
    }
    let mut manifest = String::from("# pantry feeds backup manifest\n# original\tbackup\n");
    for (original, destination) in &entries {
        manifest.push_str(&format!(
            "{}\t{}\n",
            original.display(),
            destination.display()
        ));
    }
    let manifest_path = root.join("MANIFEST.txt");
    fs::write(&manifest_path, manifest)
        .map_err(|err| format!("cannot write {}: {err}", manifest_path.display()))?;
    Ok(Backups {
        root: Some(root.to_path_buf()),
        entries,
    })
}

fn managed_write_error(path: &Path, err: &std::io::Error) -> String {
    if err.kind() == std::io::ErrorKind::PermissionDenied {
        format!(
            "cannot write {}: permission denied (pantry feeds apply needs root; run it with sudo)",
            path.display()
        )
    } else {
        format!("cannot write {}: {err}", path.display())
    }
}

fn managed_temp_path(path: &Path) -> PathBuf {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let mut name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("pantry"));
    name.push(format!(".tmp-{}-{sequence}", std::process::id()));
    path.with_file_name(name)
}

/// Write `content` to a temp file next to `path` (0644 on unix) and return the
/// temp path ready to be renamed into place. Cleans the temp file on failure.
fn stage_managed(path: &Path, content: &str) -> Result<PathBuf, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
    }
    let temp = managed_temp_path(path);
    let result = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temp, fs::Permissions::from_mode(0o644))?;
        }
        Ok(())
    })();
    if let Err(err) = result {
        let _ = fs::remove_file(&temp);
        return Err(managed_write_error(path, &err));
    }
    Ok(temp)
}

/// Atomically replace one file via temp + rename in the same directory.
fn write_managed(path: &Path, content: &str) -> Result<(), String> {
    let temp = stage_managed(path, content)?;
    if let Err(err) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(managed_write_error(path, &err));
    }
    Ok(())
}

fn restore_previous(target: &Path, saved: Option<&Path>) -> Result<(), String> {
    match saved {
        Some(saved) => {
            let content = fs::read_to_string(saved)
                .map_err(|err| format!("cannot read backup {}: {err}", saved.display()))?;
            write_managed(target, &content)
        }
        None => match fs::remove_file(target) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("cannot remove {}: {err}", target.display())),
        },
    }
}

/// Stage both managed files, then rename both into place. If a rename fails the
/// already-installed file is rolled back to its previous content (or removed
/// when it did not exist before), and the error says so plus where the backup is.
fn write_managed_pair_with<R>(
    sources: (&Path, &str),
    key: (&Path, &str),
    backup_root: &Path,
    mut rename: R,
) -> Result<Backups, String>
where
    R: FnMut(&Path, &Path) -> std::io::Result<()>,
{
    let (sources_path, sources_content) = sources;
    let (key_path, key_content) = key;
    let paths = [sources_path.to_path_buf(), key_path.to_path_buf()];
    let backups = backup_files(&paths, backup_root)?;
    let backup_hint = backups
        .root
        .as_ref()
        .map(|root| format!("backup manifest: {}/MANIFEST.txt", root.display()))
        .unwrap_or_else(|| "no previous files existed to back up".into());

    let key_temp = match stage_managed(key_path, key_content) {
        Ok(temp) => temp,
        Err(err) => return Err(format!("{err}; no files were changed ({backup_hint})")),
    };
    let sources_temp = match stage_managed(sources_path, sources_content) {
        Ok(temp) => temp,
        Err(err) => {
            let _ = fs::remove_file(&key_temp);
            return Err(format!("{err}; no files were changed ({backup_hint})"));
        }
    };

    if let Err(err) = rename(&key_temp, key_path) {
        let _ = fs::remove_file(&key_temp);
        let _ = fs::remove_file(&sources_temp);
        return Err(format!(
            "{}; no files were changed ({backup_hint})",
            managed_write_error(key_path, &err)
        ));
    }
    if let Err(err) = rename(&sources_temp, sources_path) {
        let _ = fs::remove_file(&sources_temp);
        let saved_key = backups
            .entries
            .iter()
            .find(|(original, _)| original == key_path)
            .map(|(_, saved)| saved.as_path());
        let outcome = match restore_previous(key_path, saved_key) {
            Ok(()) => format!("previous state restored ({backup_hint})"),
            Err(restore_err) => format!(
                "restore of {} failed: {restore_err}; restore manually from {backup_hint}",
                key_path.display()
            ),
        };
        return Err(format!(
            "{}; {outcome}",
            managed_write_error(sources_path, &err)
        ));
    }
    Ok(backups)
}

fn write_managed_pair(
    sources: (&Path, &str),
    key: (&Path, &str),
    backup_root: &Path,
) -> Result<Backups, String> {
    write_managed_pair_with(sources, key, backup_root, |from, to| fs::rename(from, to))
}

fn shell_quote(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('\'');
    for ch in value.chars() {
        if ch == '\'' {
            quoted.push_str("'\\''");
        } else {
            quoted.push(ch);
        }
    }
    quoted.push('\'');
    quoted
}

fn revert_remove_command(backups: &Backups) -> String {
    if backups.entries.is_empty() {
        return "nothing to restore".into();
    }
    backups
        .entries
        .iter()
        .map(|(original, saved)| {
            let parent = original
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "/".into());
            format!(
                "sudo mkdir -p {} && sudo cp {} {}",
                shell_quote(&parent),
                shell_quote(&saved.display().to_string()),
                shell_quote(&original.display().to_string())
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// `pantry feeds apply <id> [--dry-run] [--allow-paid]`.
/// Writes the two scoped files and prints the next steps (`sudo apt update`,
/// `sudo apt install …`); it never runs apt itself. `--dry-run` prints the same
/// without writing anything.
pub fn apply(id: &str, dry_run: bool, allow_paid: bool) -> ExitCode {
    if !valid_feed_id(id) {
        eprintln!("error: invalid feed id '{id}'");
        eprintln!("hint: use letters, digits, '-' or '_'");
        eprintln!("usage: pantry feeds apply <id> [--dry-run] [--allow-paid]");
        return ExitCode::from(2);
    }
    let feeds = match load_definitions() {
        Ok(feeds) => feeds,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };
    let Some(feed) = feeds.iter().find(|feed| feed.id == id) else {
        let known = feeds
            .iter()
            .map(|feed| feed.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        eprintln!("error: unknown feed '{id}'");
        eprintln!("hint: known feeds: {known}");
        return ExitCode::from(1);
    };
    if feed.paid && !allow_paid {
        eprintln!("error: feed '{}' is paid/licence-gated", feed.id);
        eprintln!("hint: pass --allow-paid to enable it explicitly");
        return ExitCode::from(1);
    }

    let sources_dir = Path::new(APT_SOURCES_DIR);
    let keyring_dir = Path::new(PANTRY_KEYRING_DIR);
    let conflicts = unmanaged_conflicts(feed, sources_dir, Path::new(APT_SOURCES_LIST));
    if !conflicts.is_empty() {
        eprintln!(
            "error: feed '{}' is already configured by an unmanaged source:",
            feed.id
        );
        for conflict in &conflicts {
            eprintln!(
                "  {} — {}",
                conflict.file,
                join_unique(&conflict.uris)
            );
        }
        eprintln!("hint: remove or disable that source first — pantry will not overwrite it");
        let stanzas = current_source_stanzas(sources_dir, Path::new(APT_SOURCES_LIST));
        let trusted = trusted_keyring_paths();
        for line in conflict_removal_lines(
            feed,
            &conflicts,
            &stanzas,
            &trusted,
            &|path| fs::read(path).ok(),
        ) {
            eprintln!("{line}");
        }
        return ExitCode::from(1);
    }

    let sources_path = managed_sources_path(sources_dir, &feed.id);
    let key_path = managed_key_path(keyring_dir, &feed.id);
    let sources_content = render_sources(feed, &key_path);
    let key_content = key_file_content(&feed.key);

    if dry_run {
        println!("pantry feeds apply {} (dry-run)", feed.id);
        if feed.paid {
            println!("paid feed — allowed via --allow-paid");
        }
        println!("\n→ {} (would write):\n", sources_path.display());
        print!("{sources_content}");
        println!(
            "\n→ {} (would write: {} bytes, key {})",
            key_path.display(),
            key_content.len(),
            feed.fingerprints.join(", ")
        );
        println!("\nnext:");
        println!("  sudo apt update");
        if feed.packages.is_empty() {
            println!("  # then install your packages with `sudo apt install <package>`");
        } else {
            println!("  sudo apt install {}", feed.packages.join(" "));
        }
        println!("revert: sudo pantry feeds remove {}", feed.id);
        return ExitCode::SUCCESS;
    }

    let root = backup_root();
    let backups = match write_managed_pair(
        (&sources_path, &sources_content),
        (&key_path, &key_content),
        &root,
    ) {
        Ok(backups) => backups,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };

    eprintln!("pantry feeds apply {} — wrote:", feed.id);
    eprintln!("  {}", sources_path.display());
    eprintln!("  {}", key_path.display());
    if let Some(root) = &backups.root {
        eprintln!("  backup manifest: {}/MANIFEST.txt", root.display());
    }
    eprintln!("\nnext:");
    eprintln!("  sudo apt update");
    if feed.packages.is_empty() {
        eprintln!("  # then install your packages with `sudo apt install <package>`");
    } else {
        eprintln!("  sudo apt install {}", feed.packages.join(" "));
    }
    eprintln!("revert: sudo pantry feeds remove {}", feed.id);
    ExitCode::SUCCESS
}

#[derive(Debug)]
pub(crate) struct RemoveOutcome {
    pub targets: Vec<PathBuf>,
    pub existed: Vec<PathBuf>,
    pub removed: Vec<PathBuf>,
    pub backups: Backups,
}

/// Delete only `pantry-<id>.sources` and `pantry-<id>.asc` under the given
/// directories (backing up any that exist first). Never touches other files.
pub(crate) fn remove_managed(
    sources_dir: &Path,
    keyring_dir: &Path,
    id: &str,
    dry_run: bool,
    backup_root: &Path,
) -> Result<RemoveOutcome, String> {
    let targets = managed_paths(sources_dir, keyring_dir, id).to_vec();
    let existed: Vec<PathBuf> = targets
        .iter()
        .filter(|path| path.exists())
        .cloned()
        .collect();
    if dry_run || existed.is_empty() {
        return Ok(RemoveOutcome {
            targets,
            existed,
            removed: Vec::new(),
            backups: Backups::empty(),
        });
    }
    let backups = backup_files(&existed, backup_root)?;
    let mut removed = Vec::new();
    for path in &existed {
        fs::remove_file(path).map_err(|err| {
            format!(
                "cannot remove {}: {err} (backup kept at {})",
                path.display(),
                backups
                    .root
                    .as_ref()
                    .map(|r| r.display().to_string())
                    .unwrap_or_default()
            )
        })?;
        removed.push(path.clone());
    }
    Ok(RemoveOutcome {
        targets,
        existed,
        removed,
        backups,
    })
}

/// `pantry feeds remove <id> [--dry-run]`.
/// Deletes only the two pantry-owned files; dpkg packages stay installed.
pub fn remove(id: &str, dry_run: bool) -> ExitCode {
    if !valid_feed_id(id) {
        eprintln!("error: invalid feed id '{id}'");
        eprintln!("hint: use letters, digits, '-' or '_'");
        eprintln!("usage: pantry feeds remove <id> [--dry-run]");
        return ExitCode::from(2);
    }
    let feeds = match load_definitions() {
        Ok(feeds) => feeds,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };
    if !feeds.iter().any(|feed| feed.id == id) {
        let known = feeds
            .iter()
            .map(|feed| feed.id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        eprintln!("error: unknown feed '{id}'");
        eprintln!("hint: known feeds: {known}");
        return ExitCode::from(1);
    }
    let sources_dir = Path::new(APT_SOURCES_DIR);
    let keyring_dir = Path::new(PANTRY_KEYRING_DIR);
    let root = backup_root();
    let outcome = match remove_managed(sources_dir, keyring_dir, id, dry_run, &root) {
        Ok(outcome) => outcome,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };

    if dry_run {
        println!("pantry feeds remove {id} (dry-run)");
        for path in &outcome.targets {
            if outcome.existed.contains(path) {
                println!("  would delete {}", path.display());
            } else {
                println!("  absent (would skip) {}", path.display());
            }
        }
        println!(
            "note: dpkg packages installed from this feed are not uninstalled; they stay and simply stop receiving updates."
        );
        return ExitCode::SUCCESS;
    }

    if outcome.existed.is_empty() {
        eprintln!(
            "pantry feeds remove {id}: nothing to remove ({} and {} are absent)",
            outcome.targets[0].display(),
            outcome.targets[1].display()
        );
    } else {
        eprintln!("pantry feeds remove {id} — removed:");
        for path in &outcome.removed {
            eprintln!("  {}", path.display());
        }
        if let Some(root) = &outcome.backups.root {
            eprintln!("  backup manifest: {}/MANIFEST.txt", root.display());
        }
        eprintln!("revert: {}", revert_remove_command(&outcome.backups));
    }
    eprintln!(
        "note: dpkg packages installed from this feed were NOT uninstalled; they remain installed and simply stop receiving updates."
    );
    ExitCode::SUCCESS
}

// ---------------------------------------------------------------------------
// Audit report
// ---------------------------------------------------------------------------

fn normalize_uri(uri: &str) -> String {
    uri.trim().trim_end_matches('/').to_ascii_lowercase()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyStatus {
    Matches,
    Mismatch,
    Absent,
}

impl KeyStatus {
    fn as_str(self) -> &'static str {
        match self {
            KeyStatus::Matches => "key-matches",
            KeyStatus::Mismatch => "key-mismatch",
            KeyStatus::Absent => "key-absent",
        }
    }
}

fn trusted_keyring_paths() -> Vec<String> {
    let mut paths = Vec::new();
    if Path::new(APT_TRUSTED_KEYRING).is_file() {
        paths.push(APT_TRUSTED_KEYRING.to_string());
    }
    if let Ok(entries) = fs::read_dir(APT_TRUSTED_KEYRING_DIR) {
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file()
                    && matches!(
                        path.extension().and_then(|ext| ext.to_str()),
                        Some("gpg") | Some("asc")
                    )
            })
            .collect();
        files.sort();
        paths.extend(files.into_iter().map(|path| path.display().to_string()));
    }
    paths
}

fn key_status_for(
    feed: &FeedDef,
    matching: &[&SourceStanza],
    trusted_keyrings: &[String],
    read_key: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> (KeyStatus, Vec<String>) {
    let mut candidates: Vec<String> = Vec::new();
    for stanza in matching {
        // A source without Signed-By is authenticated by apt against the global
        // trusted keyring (trusted.gpg + trusted.gpg.d/*), just like apt itself.
        let paths: Vec<String> = if stanza.signed_by.is_empty() {
            trusted_keyrings.to_vec()
        } else {
            stanza.signed_by.clone()
        };
        for path in paths {
            if !candidates.contains(&path) {
                candidates.push(path);
            }
        }
    }
    let pantry_key = format!("{PANTRY_KEYRING_DIR}/pantry-{}.asc", feed.id);
    if !candidates.contains(&pantry_key) {
        candidates.push(pantry_key);
    }

    let mut existing = Vec::new();
    let mut matching_paths = Vec::new();
    let mut found_any_fingerprints = false;
    let mut matches = false;
    for path in &candidates {
        let Some(bytes) = read_key(path) else {
            continue;
        };
        existing.push(path.clone());
        if let Ok(found) = pgp::fingerprints(&bytes) {
            if !found.is_empty() {
                found_any_fingerprints = true;
            }
            if found.iter().any(|fingerprint| {
                feed.fingerprints
                    .iter()
                    .any(|declared| declared.eq_ignore_ascii_case(fingerprint))
            }) {
                matches = true;
                if !matching_paths.contains(path) {
                    matching_paths.push(path.clone());
                }
            }
        }
    }

    let status = if matches {
        KeyStatus::Matches
    } else if found_any_fingerprints {
        KeyStatus::Mismatch
    } else {
        KeyStatus::Absent
    };
    let paths = if matches { matching_paths } else { existing };
    (status, paths)
}

fn basename(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
        .to_string()
}

fn join_unique(items: &[String]) -> String {
    let mut out: Vec<&str> = Vec::new();
    for item in items {
        if !out.contains(&item.as_str()) {
            out.push(item.as_str());
        }
    }
    out.join(", ")
}

fn build_report(
    feeds: &[FeedDef],
    stanzas: &[SourceStanza],
    trusted_keyrings: &[String],
    read_key: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> String {
    let mut out = String::new();
    if feeds.is_empty() {
        out.push_str("(no feed definitions)\n");
    }

    let id_width = feeds.iter().map(|feed| feed.id.len()).max().unwrap_or(0);
    for feed in feeds {
        let feed_uri = normalize_uri(&feed.uri);
        let matching: Vec<&SourceStanza> = stanzas
            .iter()
            .filter(|stanza| stanza.uris.iter().any(|uri| normalize_uri(uri) == feed_uri))
            .collect();
        let managed_name = format!("pantry-{}.sources", feed.id);
        let managed = matching
            .iter()
            .any(|stanza| basename(&stanza.file) == managed_name);
        let mut other_files: Vec<String> = Vec::new();
        for stanza in &matching {
            let name = basename(&stanza.file);
            if name != managed_name && !other_files.contains(&name) {
                other_files.push(name);
            }
        }

        let (key_status, _key_paths) =
            key_status_for(feed, &matching, trusted_keyrings, read_key);

        // State = who owns the active source file: pantry's managed file, a vendor
        // file, or nothing. The definition itself lives in `feeds/<id>.toml`.
        let state = if matching.is_empty() {
            "absent"
        } else if managed {
            "pantry"
        } else {
            "vendor"
        };
        let owner = match state {
            "absent" => "—".to_string(),
            "pantry" => managed_name.clone(),
            _ => other_files.join(", "),
        };

        let mut notes: Vec<String> = Vec::new();
        if state != "absent" {
            if key_status.as_str() != "key-matches" {
                notes.push(key_status.as_str().into());
            }
            if !matching.iter().any(|stanza| stanza.enabled) {
                notes.push("disabled".into());
            }
        }
        if managed && !other_files.is_empty() {
            notes.push(format!("duplicate: {}", other_files.join(", ")));
        }
        if feed.paid {
            notes.push("paid (gated)".into());
        }

        out.push_str(&format!(
            "{:<id_width$}  {:<6}  {}",
            feed.id, state, owner
        ));
        if !notes.is_empty() {
            out.push_str(&format!(" — {}", notes.join(", ")));
        }
        out.push('\n');
    }

    // Group all source stanzas by file; a file with any declared URI is covered.
    let mut by_file: BTreeMap<String, Vec<&SourceStanza>> = BTreeMap::new();
    for stanza in stanzas {
        by_file.entry(stanza.file.clone()).or_default().push(stanza);
    }
    let declared_uris: Vec<String> = feeds.iter().map(|feed| normalize_uri(&feed.uri)).collect();
    // (basename, uris, duplicate-of-declared-feed info: (feed id, source path, key paths to remove))
    type Duplicate = Option<(String, String, Vec<String>)>;
    let mut unmanaged: Vec<(String, String, Duplicate)> = Vec::new();
    for (file, file_stanzas) in &by_file {
        let covered = file_stanzas.iter().any(|stanza| {
            stanza.uris.iter().any(|uri| {
                declared_uris
                    .iter()
                    .any(|declared| declared == &normalize_uri(uri))
            })
        });
        if !covered {
            let uris: Vec<String> = file_stanzas
                .iter()
                .flat_map(|stanza| stanza.uris.iter().cloned())
                .collect();
            unmanaged.push((basename(file), join_unique(&uris), unmanaged_duplicate(file, file_stanzas, feeds, trusted_keyrings, read_key)));
        }
    }

    out.push('\n');
    if unmanaged.is_empty() {
        out.push_str("unmanaged sources: none\n");
    } else {
        out.push_str(&format!("unmanaged sources ({}):\n", unmanaged.len()));
        for (file, uris, dup) in &unmanaged {
            out.push_str(&format!("  {file} — {uris}\n"));
            if let Some((feed_id, source_path, key_paths)) = dup {
                out.push_str(&format!(
                    "    duplicate of declared feed '{feed_id}' (same key) — remove the vendor copy:\n    sudo rm -f {}{}\n",
                    source_path,
                    if key_paths.is_empty() {
                        String::new()
                    } else {
                        format!(" {}", key_paths.join(" "))
                    }
                ));
            }
        }
    }
    out
}

/// An unmanaged source that carries the same key as a declared feed is a duplicate of it
/// (the vendor's own apt file next to pantry's, e.g. after a vendor `.deb` install).
/// Returns `(feed id, source path, key paths to remove)` when that is the case.
fn unmanaged_duplicate(
    file: &str,
    stanzas: &[&SourceStanza],
    feeds: &[FeedDef],
    trusted_keyrings: &[String],
    read_key: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<(String, String, Vec<String>)> {
    let mut key_paths: Vec<String> = Vec::new();
    let mut explicit = false;
    for stanza in stanzas {
        let paths: &[String] = if stanza.signed_by.is_empty() {
            trusted_keyrings
        } else {
            explicit = true;
            &stanza.signed_by
        };
        for path in paths {
            if !key_paths.contains(path) {
                key_paths.push(path.clone());
            }
        }
    }
    let mut found_feed: Option<String> = None;
    'feeds: for feed in feeds {
        for path in &key_paths {
            let Some(bytes) = read_key(path) else { continue };
            let Ok(found) = pgp::fingerprints(&bytes) else { continue };
            if found.iter().any(|fingerprint| {
                feed.fingerprints
                    .iter()
                    .any(|declared| declared.eq_ignore_ascii_case(fingerprint))
            }) {
                found_feed = Some(feed.id.clone());
                break 'feeds;
            }
        }
    }
    let feed_id = found_feed?;
    // Only remove keys the source itself names (Signed-By); a key in the global trusted
    // keyring may be shared — then only the source file is removed.
    let rm_keys: Vec<String> = if explicit {
        key_paths
            .iter()
            .filter(|path| read_key(path).is_some())
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    Some((feed_id, file.to_string(), rm_keys))
}

/// Self-health warnings, run by every pantry command (stderr; never fatal).
/// Reports feed problems that mean pantry cannot manage a declared feed, or that a
/// vendor source duplicates one by key (the vendor file written by a vendor .deb).
pub fn health_warnings() -> Vec<String> {
    let feeds = match load_definitions() {
        Ok(feeds) => feeds,
        Err(err) => return vec![format!("feeds: definitions unavailable: {err}")],
    };
    let mut stanzas = scan_sources(Path::new(APT_SOURCES_DIR));
    if let Ok(content) = fs::read_to_string(APT_SOURCES_LIST) {
        stanzas.extend(parse_one_line(&content, APT_SOURCES_LIST));
    }
    let trusted_keyrings = trusted_keyring_paths();
    build_health_warnings(
        &feeds,
        &stanzas,
        &trusted_keyrings,
        &|path| fs::read(path).ok(),
        Path::new(APT_SOURCES_DIR),
        Path::new(PANTRY_KEYRING_DIR),
    )
}

fn build_health_warnings(
    feeds: &[FeedDef],
    stanzas: &[SourceStanza],
    trusted_keyrings: &[String],
    read_key: &dyn Fn(&str) -> Option<Vec<u8>>,
    sources_dir: &Path,
    keyring_dir: &Path,
) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut by_file: BTreeMap<String, Vec<&SourceStanza>> = BTreeMap::new();
    for stanza in stanzas {
        by_file.entry(stanza.file.clone()).or_default().push(stanza);
    }
    let declared_uris: Vec<String> = feeds.iter().map(|feed| normalize_uri(&feed.uri)).collect();

    // Vendor duplicate: unmanaged source (different URI) carrying a declared feed's key.
    for (file, file_stanzas) in &by_file {
        let covered = file_stanzas.iter().any(|stanza| {
            stanza.uris.iter().any(|uri| {
                declared_uris
                    .iter()
                    .any(|declared| declared == &normalize_uri(uri))
            })
        });
        if !covered {
            if let Some((feed_id, source_path, _key_paths)) =
                unmanaged_duplicate(file, file_stanzas, feeds, trusted_keyrings, read_key)
            {
                warnings.push(format!(
                    "  {feed_id} — {} (duplicate)",
                    basename(&source_path)
                ));
            }
        }
    }

    for feed in feeds {
        let pantry_src = managed_sources_path(sources_dir, &feed.id);
        let pantry_key = managed_key_path(keyring_dir, &feed.id);
        let feed_uri = normalize_uri(&feed.uri);
        let present_files: Vec<String> = by_file
            .iter()
            .filter(|(_, sts)| {
                sts.iter().any(|stanza| {
                    stanza
                        .uris
                        .iter()
                        .any(|uri| normalize_uri(uri) == feed_uri)
                })
            })
            .map(|(file, _)| basename(file))
            .collect();
        if pantry_src.exists() {
            let key_ok = read_key(&pantry_key.display().to_string())
                .and_then(|bytes| pgp::fingerprints(&bytes).ok())
                .map(|fps| {
                    fps.iter().any(|fp| {
                        feed.fingerprints
                            .iter()
                            .any(|declared| declared.eq_ignore_ascii_case(fp))
                    })
                })
                .unwrap_or(false);
            if !key_ok {
                warnings.push(format!(
                    "  {} — pantry cannot manage (key missing or mismatch)",
                    feed.id
                ));
            }
        } else if !present_files.is_empty() {
            warnings.push(format!(
                "  {} — {}",
                feed.id,
                present_files.join(", ")
            ));
        }
    }
    warnings
}

/// Basenames of configured apt source files that match no declared feed (`pantry audit`).
pub fn unmanaged_source_names() -> Result<Vec<String>, String> {
    let feeds = load_definitions()?;
    let stanzas = current_source_stanzas(Path::new(APT_SOURCES_DIR), Path::new(APT_SOURCES_LIST));
    let declared_uris: Vec<String> = feeds.iter().map(|feed| normalize_uri(&feed.uri)).collect();
    let mut by_file: std::collections::BTreeMap<String, Vec<&SourceStanza>> = Default::default();
    for stanza in &stanzas {
        by_file.entry(stanza.file.clone()).or_default().push(stanza);
    }
    let mut names: Vec<String> = Vec::new();
    for (file, file_stanzas) in &by_file {
        let covered = file_stanzas.iter().any(|stanza| {
            stanza.uris.iter().any(|uri| {
                declared_uris
                    .iter()
                    .any(|declared| declared == &normalize_uri(uri))
            })
        });
        if !covered {
            let name = basename(file);
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    Ok(names)
}

/// Build the read-only `pantry feeds audit` report. The caller decides which stream
/// the text goes to (`feeds audit` itself prints it to stdout; `upgrade` prints it to
/// stdout only in a dry-run and to stderr in a live run).
pub(crate) fn audit_report() -> Result<String, String> {
    let feeds = load_definitions()?;
    let mut stanzas = scan_sources(Path::new(APT_SOURCES_DIR));
    if let Ok(content) = fs::read_to_string(APT_SOURCES_LIST) {
        stanzas.extend(parse_one_line(&content, APT_SOURCES_LIST));
    }
    let trusted_keyrings = trusted_keyring_paths();
    Ok(build_report(
        &feeds,
        &stanzas,
        &trusted_keyrings,
        &|path| fs::read(path).ok(),
    ))
}

/// `pantry feeds audit`: read-only, no root; exit 0 on a successful report,
/// 1 when the feed definitions cannot be loaded.
pub fn audit() -> ExitCode {
    match audit_report() {
        Ok(report) => {
            print!("{report}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYNTHETIC_KEY: &str = "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\nxgYEAAAAAAE=\n-----END PGP PUBLIC KEY BLOCK-----\n";
    const SYNTHETIC_FP: &str = "BCC1653DA4E4393ADE89C8208E6D399CC45DFE81";
    const OTHER_KEY: &str = "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\nxgYEAAAAAAI=\n-----END PGP PUBLIC KEY BLOCK-----\n";

    fn feed_fixture(id: &str, extra: &str) -> String {
        format!(
            r#"
# fixture feed
id = "{id}"
name = "Demo Feed"
uri = "https://example.test/repo"
suites = ["stable"]
components = ["main"]
archs = ["amd64", "arm64"]
paid = false
fingerprints = ["{SYNTHETIC_FP}"]
key = '''
{SYNTHETIC_KEY}'''
{extra}
"#
        )
    }

    #[test]
    fn parses_feed_fixture_strings() {
        let def = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        assert_eq!(def.id, "demo");
        assert_eq!(def.name, "Demo Feed");
        assert_eq!(def.uri, "https://example.test/repo");
        assert_eq!(def.suites, vec!["stable"]);
        assert_eq!(def.components, vec!["main"]);
        assert_eq!(def.archs, vec!["amd64", "arm64"]);
        assert!(!def.paid);
        assert_eq!(def.fingerprints, vec![SYNTHETIC_FP]);
        assert!(def.key.starts_with("-----BEGIN PGP PUBLIC KEY BLOCK-----"));
        assert!(def.key.ends_with("-----END PGP PUBLIC KEY BLOCK-----\n"));

        let paid = FeedDef::parse(&feed_fixture("demo", "").replace("paid = false", "paid = true"))
            .unwrap();
        assert!(paid.paid);
    }

    #[test]
    fn parses_optional_packages_field() {
        let def = FeedDef::parse(&feed_fixture(
            "demo",
            "packages = [\"demo-pkg\", \"demo-cli\"]\n",
        ))
        .unwrap();
        assert_eq!(def.packages, vec!["demo-pkg", "demo-cli"]);
        let edge = FeedDef::parse(include_str!("../feeds/microsoft-edge.toml")).unwrap();
        assert_eq!(edge.packages, vec!["microsoft-edge-stable"]);
    }

    #[test]
    fn parses_spaced_fingerprint() {
        let text = feed_fixture("demo", "").replace(
            SYNTHETIC_FP,
            "BCC1 653D A4E4 393A DE89 C820 8E6D 399C C45D FE81",
        );
        let def = FeedDef::parse(&text).unwrap();
        assert_eq!(def.fingerprints, vec![SYNTHETIC_FP]);
    }

    #[test]
    fn rejects_invalid_feed_fixtures() {
        assert!(FeedDef::parse(&feed_fixture("../bad", "")).is_err());
        assert!(FeedDef::parse(&feed_fixture("demo", "unknown = 1\n")).is_err());
        assert!(
            FeedDef::parse(&feed_fixture("demo", "").replace("paid = false", "paid = maybe"))
                .is_err()
        );
        let missing_key =
            feed_fixture("demo", "").replace(&format!("key = '''\n{SYNTHETIC_KEY}'''"), "");
        assert!(FeedDef::parse(&missing_key).is_err());
        let bad_fp = feed_fixture("demo", "")
            .replace(SYNTHETIC_FP, "0000000000000000000000000000000000000000");
        assert!(FeedDef::parse(&bad_fp).is_err());
        assert!(FeedDef::parse("id = \"a\"\nid = \"b\"\n").is_err());
    }

    #[test]
    fn parses_committed_feeds_and_matches_keys() {
        let edge = FeedDef::parse(include_str!("../feeds/microsoft-edge.toml")).unwrap();
        assert_eq!(edge.id, "microsoft-edge");
        assert_eq!(edge.archs, vec!["amd64"]);
        assert_eq!(
            edge.fingerprints,
            vec!["BC528686B50D79E339D3721CEB3E94ADBE1229CF"]
        );
        assert!(!edge.paid);

        let docker = FeedDef::parse(include_str!("../feeds/docker.toml")).unwrap();
        assert_eq!(docker.id, "docker");
        assert_eq!(docker.suites, vec!["trixie"]);
        assert_eq!(docker.components, vec!["stable"]);
        assert_eq!(docker.archs, vec!["amd64", "arm64"]);
        assert_eq!(
            docker.fingerprints,
            vec!["9DC858229FC7DD38854AE2D88D81803C0EBFCD88"]
        );
        assert!(!docker.paid);

        // Batch 2: the free third-party sources verified from the workstation.
        type FeedExpectation<'a> = (
            &'a str,
            &'a str,
            &'a [&'a str],
            &'a [&'a str],
            &'a [&'a str],
            &'a [&'a str],
            &'a [&'a str],
        );
        let batch2: [FeedExpectation; 8] = [
            (
                "google-chrome",
                "https://dl.google.com/linux/chrome-stable/deb/",
                &["stable"],
                &["main"],
                &["amd64"],
                &["google-chrome-stable"],
                &["EB4C1BFD4F042F6DDDCCEC917721F63BD38B4796"],
            ),
            (
                "sublime-text",
                "https://download.sublimetext.com/",
                &["apt/stable/"],
                &[],
                &[],
                &["sublime-text"],
                &[
                    "1EDDE2CDFC025D17F6DA9EC0ADAE6AD28A8F901A",
                    "1B64279675A4299DCFC70858CA464A9A222D23D0",
                    "EBC733B78AAB352DC773BF857FE2FA12CF6E38F2",
                ],
            ),
            (
                "vscode",
                "https://packages.microsoft.com/repos/code",
                &["stable"],
                &["main"],
                &["amd64"],
                &["code"],
                &["BC528686B50D79E339D3721CEB3E94ADBE1229CF"],
            ),
            (
                "dbeaver",
                "https://dbeaver.io/debs/dbeaver-ce",
                &["/"],
                &[],
                &[],
                &["dbeaver-ce"],
                &["BDFB19F681514B43875D16FA132C13A8A330F403"],
            ),
            (
                "claude-desktop",
                "https://downloads.claude.ai/claude-desktop/apt/stable",
                &["stable"],
                &["main"],
                &["amd64", "arm64"],
                &["claude-desktop"],
                &["31DDDE24DDFAB679F42D7BD2BAA929FF1A7ECACE"],
            ),
            (
                "cloudflared",
                "https://pkg.cloudflare.com/cloudflared",
                &["any"],
                &["main"],
                &[],
                &["cloudflared"],
                &["CC94B39C77AE7342A68B89628A682D308D4E5E73"],
            ),
            (
                "charm",
                "https://repo.charm.sh/apt/",
                &["*"],
                &["*"],
                &[],
                &["glow"],
                &["ED927B38BE981E53CA09153D03BBF595D4DFD35C"],
            ),
            (
                "codelite",
                "https://repos.codelite.org/debian/",
                &["trixie"],
                &["devel"],
                &[],
                &["codelite"],
                &["BFFA7CB78DC3C9A1FDCEAA874BCAF464DA04009B"],
            ),
        ];
        for (id, uri, suites, components, archs, packages, fingerprints) in batch2 {
            let text = match id {
                "google-chrome" => include_str!("../feeds/google-chrome.toml"),
                "sublime-text" => include_str!("../feeds/sublime-text.toml"),
                "vscode" => include_str!("../feeds/vscode.toml"),
                "dbeaver" => include_str!("../feeds/dbeaver.toml"),
                "claude-desktop" => include_str!("../feeds/claude-desktop.toml"),
                "cloudflared" => include_str!("../feeds/cloudflared.toml"),
                "charm" => include_str!("../feeds/charm.toml"),
                "codelite" => include_str!("../feeds/codelite.toml"),
                _ => unreachable!(),
            };
            let def = FeedDef::parse(text).unwrap();
            assert_eq!(def.id, id);
            assert_eq!(def.uri, uri);
            assert_eq!(def.suites, suites);
            assert_eq!(def.components, components);
            assert_eq!(def.archs, archs);
            assert_eq!(def.packages, packages);
            assert_eq!(def.fingerprints, fingerprints);
            assert!(!def.paid);
        }
    }

    #[test]
    fn embedded_feed_list_covers_all_committed_definitions() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("feeds");
        let mut expected: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("toml"))
            .map(|path| path.file_stem().unwrap().to_string_lossy().into_owned())
            .collect();
        expected.sort();
        let defs = load_embedded().unwrap();
        let ids: Vec<String> = defs.iter().map(|def| def.id.clone()).collect();
        assert_eq!(ids, expected);
    }

    #[test]
    fn parses_deb822_fixture() {
        let text = "\
Types: deb
Enabled: yes
URIs: https://download.docker.com/linux/debian
Suites: trixie
Components: stable
Architectures: amd64
Signed-By: /etc/apt/keyrings/docker.asc

# a disabled stanza
Types: deb
Enabled: no
URIs: https://example.test/repo/
Suites: stable
Components: main
Signed-By: /usr/share/keyrings/a.gpg
 /etc/apt/keyrings/b.asc
";
        let stanzas = parse_deb822(text, "fixture.sources");
        assert_eq!(stanzas.len(), 2);
        assert_eq!(
            stanzas[0].uris,
            vec!["https://download.docker.com/linux/debian"]
        );
        assert!(stanzas[0].enabled);
        assert_eq!(stanzas[0].signed_by, vec!["/etc/apt/keyrings/docker.asc"]);
        assert!(!stanzas[1].enabled);
        assert_eq!(stanzas[1].uris, vec!["https://example.test/repo/"]);
        assert_eq!(
            stanzas[1].signed_by,
            vec!["/usr/share/keyrings/a.gpg", "/etc/apt/keyrings/b.asc"]
        );
    }

    #[test]
    fn parses_one_line_list_fixture() {
        let text = "\
# comment
deb [arch=amd64 signed-by=/usr/share/keyrings/microsoft.gpg] https://packages.microsoft.com/repos/code stable main
deb https://repos.codelite.org/debian/ trixie devel
deb [trusted=yes signed-by=/etc/apt/keyrings/x.asc] https://example.test/repo stable main
";
        let stanzas = parse_one_line(text, "fixture.list");
        assert_eq!(stanzas.len(), 3);
        assert_eq!(
            stanzas[0].uris,
            vec!["https://packages.microsoft.com/repos/code"]
        );
        assert_eq!(
            stanzas[0].signed_by,
            vec!["/usr/share/keyrings/microsoft.gpg"]
        );
        assert!(stanzas[1].signed_by.is_empty());
        assert_eq!(stanzas[2].signed_by, vec!["/etc/apt/keyrings/x.asc"]);
        assert!(stanzas.iter().all(|stanza| stanza.enabled));
    }

    #[test]
    fn report_matches_mismatch_absent_and_unmanaged() {
        let matching_feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let missing_feed = FeedDef::parse(
            &feed_fixture("absent-feed", "")
                .replace("https://example.test/repo", "https://absent.test/repo"),
        )
        .unwrap();
        let feeds = vec![matching_feed, missing_feed];

        let stanzas = vec![
            SourceStanza {
                file: "/etc/apt/sources.list.d/demo.sources".into(),
                uris: vec!["https://example.test/repo/".into()],
                enabled: true,
                signed_by: vec!["/etc/apt/keyrings/demo.asc".into()],
            },
            SourceStanza {
                file: "/etc/apt/sources.list.d/other.sources".into(),
                uris: vec!["https://other.test/repo".into()],
                enabled: true,
                signed_by: vec![],
            },
        ];

        let matching_report = build_report(&feeds, &stanzas, &[], &|path| {
            if path == "/etc/apt/keyrings/demo.asc" {
                Some(SYNTHETIC_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(matching_report.contains("vendor  demo.sources\n"));
        assert!(matching_report.contains("absent-feed  absent  —\n"));
        assert!(matching_report.contains("unmanaged sources (1):"));
        assert!(matching_report.contains("other.sources — https://other.test/repo"));
        assert!(!matching_report.contains("demo.sources —"));

        let mismatch_report = build_report(&feeds, &stanzas, &[], &|path| {
            if path == "/etc/apt/keyrings/demo.asc" {
                Some(OTHER_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(mismatch_report.contains("vendor  demo.sources — key-mismatch"));

        let absent_key_report = build_report(&feeds, &stanzas, &[], &|_| None);
        assert!(absent_key_report.contains("vendor  demo.sources — key-absent"));
    }

    #[test]
    fn conflict_removal_lines_cover_sole_key_shared_key_trusted_keyring_and_sources_list() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let conflict = SourceStanza {
            file: "/etc/apt/sources.list.d/demo.list".into(),
            uris: vec!["https://example.test/repo".into()],
            enabled: true,
            signed_by: vec!["/etc/apt/keyrings/demo.gpg".into()],
        };
        let lines = conflict_removal_lines(
            &feed,
            std::slice::from_ref(&conflict),
            std::slice::from_ref(&conflict),
            &[],
            &|_| None,
        );
        assert_eq!(
            lines,
            vec!["  sudo rm -f '/etc/apt/sources.list.d/demo.list' '/etc/apt/keyrings/demo.gpg'"]
        );

        // A key another source file still references is left alone.
        let other = SourceStanza {
            file: "/etc/apt/sources.list.d/other.list".into(),
            uris: vec!["https://other.test/repo".into()],
            enabled: true,
            signed_by: vec!["/etc/apt/keyrings/demo.gpg".into()],
        };
        let lines = conflict_removal_lines(
            &feed,
            std::slice::from_ref(&conflict),
            &[conflict.clone(), other],
            &[],
            &|_| None,
        );
        assert_eq!(
            lines,
            vec!["  sudo rm -f '/etc/apt/sources.list.d/demo.list'"]
        );

        // Global trusted keyring: only a keyring file whose keys all belong to the feed.
        let global = SourceStanza {
            file: "/etc/apt/sources.list.d/demo.list".into(),
            uris: vec!["https://example.test/repo".into()],
            enabled: true,
            signed_by: vec![],
        };
        let trusted = vec![
            "/etc/apt/trusted.gpg".to_string(),
            "/etc/apt/trusted.gpg.d/demo.asc".to_string(),
            "/etc/apt/trusted.gpg.d/debian.asc".to_string(),
        ];
        let lines = conflict_removal_lines(
            &feed,
            std::slice::from_ref(&global),
            std::slice::from_ref(&global),
            &trusted,
            &|path| {
                if path == "/etc/apt/trusted.gpg.d/demo.asc" {
                    Some(SYNTHETIC_KEY.as_bytes().to_vec())
                } else {
                    None
                }
            },
        );
        assert_eq!(
            lines,
            vec!["  sudo rm -f '/etc/apt/sources.list.d/demo.list' '/etc/apt/trusted.gpg.d/demo.asc'"]
        );

        // A sources.list conflict is an edit, never an rm of the shared file.
        let list = SourceStanza {
            file: "/etc/apt/sources.list".into(),
            uris: vec!["https://example.test/repo".into()],
            enabled: true,
            signed_by: vec![],
        };
        let lines = conflict_removal_lines(
            &feed,
            std::slice::from_ref(&list),
            std::slice::from_ref(&list),
            &[],
            &|_| None,
        );
        assert!(lines[0].starts_with("  edit '/etc/apt/sources.list'"), "{}", lines[0]);
    }

    #[test]
    fn health_warnings_cover_vendor_duplicate_and_broken_key() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let tmp = std::env::temp_dir().join(format!("pantry-health-test-{}", std::process::id()));
        let sources_dir = tmp.join("sources.list.d");
        let keyring_dir = tmp.join("keyrings");
        std::fs::create_dir_all(&sources_dir).unwrap();
        std::fs::create_dir_all(&keyring_dir).unwrap();

        // declared feed present via a vendor file, no pantry source / key
        let stanzas = vec![SourceStanza {
            file: "/etc/apt/sources.list.d/vendor.sources".into(),
            uris: vec!["https://example.test/repo".into()],
            enabled: true,
            signed_by: vec![],
        }];
        let w = build_health_warnings(
            std::slice::from_ref(&feed),
            &stanzas,
            &[],
            &|_| None,
            &sources_dir,
            &keyring_dir,
        );
        assert!(w.iter().any(|x| x.contains("demo — vendor.sources")));

        // pantry source present, key missing -> pantry cannot manage it
        std::fs::write(sources_dir.join("pantry-demo.sources"), "Types: deb\n").unwrap();
        let stanzas = vec![SourceStanza {
            file: sources_dir.join("pantry-demo.sources").display().to_string(),
            uris: vec!["https://example.test/repo".into()],
            enabled: true,
            signed_by: vec![keyring_dir.join("pantry-demo.asc").display().to_string()],
        }];
        let w = build_health_warnings(
            std::slice::from_ref(&feed),
            &stanzas,
            &[],
            &|_| None,
            &sources_dir,
            &keyring_dir,
        );
        assert!(w.iter().any(|x| x.contains("pantry cannot manage")));

        // duplicate vendor file by key (different URI)
        let stanzas = vec![SourceStanza {
            file: "/etc/apt/sources.list.d/vendor-dup.sources".into(),
            uris: vec!["https://vendor.test/repo".into()],
            enabled: true,
            signed_by: vec!["/usr/share/keyrings/demo.gpg".into()],
        }];
        let w = build_health_warnings(
            std::slice::from_ref(&feed),
            &stanzas,
            &[],
            &|path| {
                if path == "/usr/share/keyrings/demo.gpg" {
                    Some(SYNTHETIC_KEY.as_bytes().to_vec())
                } else {
                    None
                }
            },
            &sources_dir,
            &keyring_dir,
        );
        assert!(w.iter().any(|x| x.contains("duplicate")));

        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn report_flags_unmanaged_duplicate_by_key_and_prints_removal() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let stanzas = vec![SourceStanza {
            file: "/etc/apt/sources.list.d/demo-vendor.sources".into(),
            uris: vec!["https://vendor.test/repo".into()],
            enabled: true,
            signed_by: vec!["/usr/share/keyrings/demo.gpg".into()],
        }];
        let report = build_report(&[feed], &stanzas, &[], &|path| {
            if path == "/usr/share/keyrings/demo.gpg" {
                Some(SYNTHETIC_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(report.contains("duplicate of declared feed 'demo'"));
        assert!(report.contains(
            "sudo rm -f /etc/apt/sources.list.d/demo-vendor.sources /usr/share/keyrings/demo.gpg"
        ));
    }

    #[test]
    fn report_uses_trusted_keyring_when_source_has_no_signed_by() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let stanzas = vec![SourceStanza {
            file: "/etc/apt/sources.list.d/demo.list".into(),
            uris: vec!["https://example.test/repo".into()],
            enabled: true,
            signed_by: vec![],
        }];
        let trusted = vec!["/etc/apt/trusted.gpg.d/demo.asc".to_string()];
        let report = build_report(&[feed], &stanzas, &trusted, &|path| {
            if path == "/etc/apt/trusted.gpg.d/demo.asc" {
                Some(SYNTHETIC_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(report.contains("demo  vendor  demo.list\n"));
    }

    #[test]
    fn report_states_pantry_owner_and_duplicate() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let pantry_key = "/etc/apt/keyrings/pantry-demo.asc";
        let managed_only = vec![SourceStanza {
            file: "/etc/apt/sources.list.d/pantry-demo.sources".into(),
            uris: vec!["https://example.test/repo".into()],
            enabled: true,
            signed_by: vec![pantry_key.into()],
        }];
        let report = build_report(std::slice::from_ref(&feed), &managed_only, &[], &|path| {
            if path == pantry_key {
                Some(SYNTHETIC_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(report.contains("demo  pantry  pantry-demo.sources\n"));

        // A vendor copy next to pantry's file is flagged as a duplicate.
        let mut both = managed_only.clone();
        both.push(SourceStanza {
            file: "/etc/apt/sources.list.d/demo.list".into(),
            uris: vec!["https://example.test/repo".into()],
            enabled: true,
            signed_by: vec![],
        });
        let report = build_report(&[feed], &both, &[], &|path| {
            if path == pantry_key {
                Some(SYNTHETIC_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(report.contains("pantry  pantry-demo.sources — duplicate: demo.list"));
    }

    #[test]
    fn renders_flat_repo_without_components_or_archs() {
        let sublime = FeedDef::parse(include_str!("../feeds/sublime-text.toml")).unwrap();
        assert_eq!(
            render_sources(
                &sublime,
                Path::new("/etc/apt/keyrings/pantry-sublime-text.asc")
            ),
            "Types: deb\n\
URIs: https://download.sublimetext.com/\n\
Suites: apt/stable/\n\
Signed-By: /etc/apt/keyrings/pantry-sublime-text.asc\n"
        );
        let report = build_report(
            &[sublime],
            &[SourceStanza {
                file: "/etc/apt/sources.list.d/sublime-text.sources".into(),
                uris: vec!["https://download.sublimetext.com/".into()],
                enabled: true,
                signed_by: vec![],
            }],
            &[],
            &|_| None,
        );
        assert!(report.contains("vendor  sublime-text.sources"));
    }

    #[test]
    fn report_marks_disabled_source_and_paid_feed() {
        let text = feed_fixture("demo", "").replace("paid = false", "paid = true");
        let feed = FeedDef::parse(&text).unwrap();
        let stanzas = vec![SourceStanza {
            file: "/etc/apt/sources.list.d/demo.sources".into(),
            uris: vec!["https://example.test/repo".into()],
            enabled: false,
            signed_by: vec![],
        }];
        let report = build_report(&[feed], &stanzas, &[], &|_| None);
        assert!(report.contains("demo  vendor  demo.sources — key-absent, disabled, paid (gated)"));
    }

    fn temp_dir(label: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "pantry-test-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        base
    }

    #[test]
    fn renders_deb822_fixture_with_scoped_signed_by() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let key_path = Path::new("/etc/apt/keyrings/pantry-demo.asc");
        assert_eq!(
            render_sources(&feed, key_path),
            "Types: deb\n\
URIs: https://example.test/repo\n\
Suites: stable\n\
Components: main\n\
Architectures: amd64 arm64\n\
Signed-By: /etc/apt/keyrings/pantry-demo.asc\n"
        );
        assert_eq!(key_file_content(&feed.key), SYNTHETIC_KEY);
        assert!(key_file_content("abc").ends_with('\n'));
    }

    #[test]
    fn detects_unmanaged_source_conflict_but_allows_managed_file() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let base = temp_dir("conflicts");
        let sources_dir = base.join("sources.list.d");
        fs::create_dir_all(&sources_dir).unwrap();
        let sources_list = base.join("sources.list");

        fs::write(
            sources_dir.join("pantry-demo.sources"),
            "Types: deb\nURIs: https://example.test/repo\nSuites: stable\nComponents: main\n",
        )
        .unwrap();
        fs::write(
            sources_dir.join("other.sources"),
            "Types: deb\nURIs: https://other.test/repo\nSuites: stable\nComponents: main\n",
        )
        .unwrap();
        assert!(unmanaged_conflicts(&feed, &sources_dir, &sources_list).is_empty());

        fs::write(
            sources_dir.join("vendor.sources"),
            "Types: deb\nURIs: https://example.test/repo/\nSuites: stable\nComponents: main\n",
        )
        .unwrap();
        let conflicts = unmanaged_conflicts(&feed, &sources_dir, &sources_list);
        assert_eq!(conflicts.len(), 1);
        assert!(conflicts[0].file.ends_with("vendor.sources"));

        fs::remove_file(sources_dir.join("vendor.sources")).unwrap();
        fs::write(
            &sources_list,
            "deb [signed-by=/usr/share/keyrings/x.gpg] https://example.test/repo stable main\n",
        )
        .unwrap();
        let conflicts = unmanaged_conflicts(&feed, &sources_dir, &sources_list);
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].file, sources_list.display().to_string());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_scope_deletes_only_the_two_managed_files() {
        let base = temp_dir("remove-scope");
        let sources_dir = base.join("sources.list.d");
        let keyring_dir = base.join("keyrings");
        let backup_root = base.join("backup");
        fs::create_dir_all(&sources_dir).unwrap();
        fs::create_dir_all(&keyring_dir).unwrap();

        let managed_sources = managed_sources_path(&sources_dir, "demo");
        let managed_key = managed_key_path(&keyring_dir, "demo");
        let untouched = [
            sources_dir.join("other.sources"),
            sources_dir.join("pantry-demo-extra.sources"),
            sources_dir.join("pantry-demo.list"),
            keyring_dir.join("demo.asc"),
            keyring_dir.join("pantry-demo.asc.bak"),
        ];
        fs::write(&managed_sources, "managed sources").unwrap();
        fs::write(&managed_key, "managed key").unwrap();
        for path in &untouched {
            fs::write(path, "keep me").unwrap();
        }

        // Dry-run reports the two targets and leaves everything in place.
        let dry = remove_managed(&sources_dir, &keyring_dir, "demo", true, &backup_root).unwrap();
        assert_eq!(dry.targets, vec![managed_sources.clone(), managed_key.clone()]);
        assert_eq!(dry.existed.len(), 2);
        assert!(dry.removed.is_empty());
        assert!(managed_sources.exists() && managed_key.exists());
        assert!(!backup_root.exists());

        let outcome = remove_managed(&sources_dir, &keyring_dir, "demo", false, &backup_root).unwrap();
        assert_eq!(outcome.removed, vec![managed_sources.clone(), managed_key.clone()]);
        assert!(!managed_sources.exists());
        assert!(!managed_key.exists());
        for path in &untouched {
            assert!(path.exists(), "remove must not touch {}", path.display());
            assert_eq!(fs::read_to_string(path).unwrap(), "keep me");
        }

        // Existing files were backed up with a manifest and are restorable.
        let manifest = fs::read_to_string(backup_root.join("MANIFEST.txt")).unwrap();
        assert!(manifest.contains(&managed_sources.display().to_string()));
        assert!(manifest.contains(&managed_key.display().to_string()));
        assert_eq!(outcome.backups.entries.len(), 2);
        for (original, saved) in &outcome.backups.entries {
            let expected = if original == &managed_sources {
                "managed sources"
            } else {
                "managed key"
            };
            assert_eq!(fs::read_to_string(saved).unwrap(), expected);
        }
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn revert_command_shell_quotes_paths_with_spaces() {
        let base = temp_dir("revert space");
        let root = base.join("backup dir");
        let original = base.join("orig dir").join("pantry-demo.sources");
        fs::create_dir_all(original.parent().unwrap()).unwrap();
        fs::write(&original, "content").unwrap();
        let backups = backup_files(std::slice::from_ref(&original), &root).unwrap();
        let saved = &backups.entries[0].1;
        let command = revert_remove_command(&backups);

        assert!(command.contains(&format!(
            "sudo mkdir -p '{}'",
            original.parent().unwrap().display()
        )));
        assert!(command.contains(&format!(
            "sudo cp '{}' '{}'",
            saved.display(),
            original.display()
        )));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn default_backup_roots_do_not_collide_within_one_second() {
        let first = default_backup_root(1_700_000_000);
        let second = default_backup_root(1_700_000_000);
        assert_ne!(first, second);
        let name = first.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.contains("1700000000"));
        assert!(name.contains(&std::process::id().to_string()));
    }
    fn assert_no_temp_files(dir: &Path) {
        for entry in fs::read_dir(dir).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            assert!(!name.contains(".tmp-"), "leftover temp file {name}");
        }
    }

    #[test]
    fn apply_rolls_back_first_file_when_second_rename_fails() {
        let base = temp_dir("apply-rollback-existing");
        let sources_dir = base.join("sources.list.d");
        let keyring_dir = base.join("keyrings");
        let backup_root = base.join("backup");
        fs::create_dir_all(&sources_dir).unwrap();
        fs::create_dir_all(&keyring_dir).unwrap();
        let sources_path = managed_sources_path(&sources_dir, "demo");
        let key_path = managed_key_path(&keyring_dir, "demo");
        fs::write(&sources_path, "old sources").unwrap();
        fs::write(&key_path, "old key").unwrap();

        let mut calls = 0;
        let result = write_managed_pair_with(
            (&sources_path, "new sources"),
            (&key_path, "new key"),
            &backup_root,
            |from, to| {
                calls += 1;
                if calls == 2 {
                    Err(std::io::Error::other("injected rename failure"))
                } else {
                    fs::rename(from, to)
                }
            },
        );
        let err = result.unwrap_err();
        assert!(err.contains("previous state restored"), "{err}");
        assert!(
            err.contains(&format!("{}/MANIFEST.txt", backup_root.display())),
            "{err}"
        );
        assert_eq!(fs::read_to_string(&sources_path).unwrap(), "old sources");
        assert_eq!(fs::read_to_string(&key_path).unwrap(), "old key");
        assert_no_temp_files(&sources_dir);
        assert_no_temp_files(&keyring_dir);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn apply_rolls_back_fresh_key_on_second_file_failure() {
        let base = temp_dir("apply-rollback-fresh");
        let sources_dir = base.join("sources.list.d");
        let keyring_dir = base.join("keyrings");
        let backup_root = base.join("backup");
        let sources_path = managed_sources_path(&sources_dir, "demo");
        let key_path = managed_key_path(&keyring_dir, "demo");

        let mut calls = 0;
        let result = write_managed_pair_with(
            (&sources_path, "new sources"),
            (&key_path, "new key"),
            &backup_root,
            |from, to| {
                calls += 1;
                if calls == 2 {
                    Err(std::io::Error::other("injected rename failure"))
                } else {
                    fs::rename(from, to)
                }
            },
        );
        let err = result.unwrap_err();
        assert!(err.contains("previous state restored"), "{err}");
        assert!(
            err.contains("no previous files existed to back up"),
            "{err}"
        );
        assert!(!sources_path.exists());
        assert!(!key_path.exists());
        assert_no_temp_files(&sources_dir);
        assert_no_temp_files(&keyring_dir);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn apply_cleans_staged_temp_and_keeps_previous_file_on_stage_failure() {
        let base = temp_dir("apply-stage-failure");
        let keyring_dir = base.join("keyrings");
        let backup_root = base.join("backup");
        fs::create_dir_all(&keyring_dir).unwrap();
        let key_path = managed_key_path(&keyring_dir, "demo");
        fs::write(&key_path, "old key").unwrap();

        // The sources parent is a regular file, so staging the second file fails.
        let blocked = base.join("blocked");
        fs::write(&blocked, "not a directory").unwrap();
        let sources_path = blocked.join("pantry-demo.sources");

        let err = write_managed_pair(
            (&sources_path, "new sources"),
            (&key_path, "new key"),
            &backup_root,
        )
        .unwrap_err();
        assert!(err.contains("no files were changed"), "{err}");
        assert!(
            err.contains(&format!("{}/MANIFEST.txt", backup_root.display())),
            "{err}"
        );
        assert_eq!(fs::read_to_string(&key_path).unwrap(), "old key");
        assert_no_temp_files(&keyring_dir);
        let _ = fs::remove_dir_all(&base);
    }
}
