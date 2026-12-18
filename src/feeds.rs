//! `pantry feeds audit` — declarative third-party apt feed registry (read-only).
//!
//! Feed definitions live in `feeds/<id>.toml` (embedded into the binary as a
//! fallback, or discovered from the working tree / `PANTRY_FEEDS_DIR`). Audit
//! compares the declared feeds with the apt sources present under
//! `/etc/apt/sources.list.d` and the fingerprints of the referenced key files.
//!
//! Nothing here writes files, invokes sudo, uses the network, or resolves
//! packages. Exit code is always 0.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::pgp;

const APT_SOURCES_DIR: &str = "/etc/apt/sources.list.d";
const APT_SOURCES_LIST: &str = "/etc/apt/sources.list";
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
        let suites = required_string_array(&table, "suites", &id)?;
        let components = required_string_array(&table, "components", &id)?;
        let archs = required_string_array(&table, "archs", &id)?;
        let paid = match table.get("paid") {
            None => false,
            Some(Value::Bool(value)) => *value,
            Some(_) => return Err(format!("feed '{id}': field 'paid' must be a boolean")),
        };
        let raw_fingerprints = string_array(&table, "fingerprints", &id, true)?;
        let mut fingerprints = Vec::new();
        for raw in raw_fingerprints {
            let normalized = normalize_fingerprint(&raw)
                .map_err(|err| format!("feed '{id}': bad fingerprint '{raw}': {err}"))?;
            if !fingerprints.contains(&normalized) {
                fingerprints.push(normalized);
            }
        }
        let key = required_string(&table, "key")?;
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
) -> Result<Vec<String>, String> {
    string_array(table, field, id, false)
}

fn string_array(
    table: &BTreeMap<String, Value>,
    field: &str,
    id: &str,
    allow_whitespace: bool,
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
    if out.is_empty() {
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
            let ch = self.text[self.pos..].chars().next().unwrap();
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
            let ch = self.text[self.pos..].chars().next().unwrap();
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
    let mut defs = vec![
        FeedDef::parse(include_str!("../feeds/microsoft-edge.toml"))
            .map_err(|err| format!("embedded feeds/microsoft-edge.toml: {err}"))?,
        FeedDef::parse(include_str!("../feeds/docker.toml"))
            .map_err(|err| format!("embedded feeds/docker.toml: {err}"))?,
    ];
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

fn key_status_for(
    feed: &FeedDef,
    matching: &[&SourceStanza],
    read_key: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> (KeyStatus, Vec<String>) {
    let mut candidates: Vec<String> = Vec::new();
    for stanza in matching {
        for path in &stanza.signed_by {
            if !candidates.contains(path) {
                candidates.push(path.clone());
            }
        }
    }
    let pantry_key = format!("{PANTRY_KEYRING_DIR}/pantry-{}.asc", feed.id);
    if !candidates.contains(&pantry_key) {
        candidates.push(pantry_key);
    }

    let mut existing = Vec::new();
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
    (status, existing)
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
    read_key: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "pantry feeds audit — {} declared feed(s)\n\n",
        feeds.len()
    ));
    if feeds.is_empty() {
        out.push_str("(no feed definitions)\n");
    }

    for feed in feeds {
        let feed_uri = normalize_uri(&feed.uri);
        let matching: Vec<&SourceStanza> = stanzas
            .iter()
            .filter(|stanza| stanza.uris.iter().any(|uri| normalize_uri(uri) == feed_uri))
            .collect();
        let present = !matching.is_empty();
        let enabled = matching.iter().any(|stanza| stanza.enabled);
        let (key_status, key_paths) = key_status_for(feed, &matching, read_key);

        out.push_str(&format!(
            "{} — declared / {} / {} / {}{}\n",
            feed.id,
            if present { "present" } else { "not present" },
            key_status.as_str(),
            if enabled { "enabled" } else { "disabled" },
            if feed.paid { " (paid — gated)" } else { "" }
        ));
        out.push_str(&format!(
            "  {} · {} · suites {} · components {} · archs {}\n",
            if feed.paid { "paid (gated)" } else { "free" },
            feed.uri,
            feed.suites.join(" "),
            feed.components.join(" "),
            feed.archs.join(", ")
        ));
        if present {
            let files: Vec<String> = matching
                .iter()
                .map(|stanza| basename(&stanza.file))
                .collect();
            out.push_str(&format!("  source: {}\n", join_unique(&files)));
        }
        if !key_paths.is_empty() {
            out.push_str(&format!("  key: {}\n", join_unique(&key_paths)));
        }
    }

    // Group all source stanzas by file; a file with any declared URI is covered.
    let mut by_file: BTreeMap<String, Vec<&SourceStanza>> = BTreeMap::new();
    for stanza in stanzas {
        by_file.entry(stanza.file.clone()).or_default().push(stanza);
    }
    let declared_uris: Vec<String> = feeds.iter().map(|feed| normalize_uri(&feed.uri)).collect();
    let mut unmanaged = Vec::new();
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
            unmanaged.push((basename(file), join_unique(&uris)));
        }
    }

    out.push('\n');
    if unmanaged.is_empty() {
        out.push_str("unmanaged sources: none\n");
    } else {
        out.push_str(&format!("unmanaged sources ({}):\n", unmanaged.len()));
        for (file, uris) in unmanaged {
            out.push_str(&format!("  {file} — {uris}\n"));
        }
    }
    out
}

/// `pantry feeds audit`: read-only, no root, exit 0 always.
pub fn audit() -> ExitCode {
    let feeds = match load_definitions() {
        Ok(feeds) => feeds,
        Err(err) => {
            eprintln!("pantry feeds audit: {err}");
            return ExitCode::SUCCESS;
        }
    };

    let mut stanzas = scan_sources(Path::new(APT_SOURCES_DIR));
    if let Ok(content) = fs::read_to_string(APT_SOURCES_LIST) {
        stanzas.extend(parse_one_line(&content, APT_SOURCES_LIST));
    }

    let report = build_report(&feeds, &stanzas, &|path| fs::read(path).ok());
    print!("{report}");
    ExitCode::SUCCESS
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

        let matching_report = build_report(&feeds, &stanzas, &|path| {
            if path == "/etc/apt/keyrings/demo.asc" {
                Some(SYNTHETIC_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(matching_report.contains("demo — declared / present / key-matches / enabled"));
        assert!(matching_report
            .contains("absent-feed — declared / not present / key-absent / disabled"));
        assert!(matching_report.contains("unmanaged sources (1):"));
        assert!(matching_report.contains("other.sources — https://other.test/repo"));
        assert!(!matching_report.contains("demo.sources —"));

        let mismatch_report = build_report(&feeds, &stanzas, &|path| {
            if path == "/etc/apt/keyrings/demo.asc" {
                Some(OTHER_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(mismatch_report.contains("demo — declared / present / key-mismatch / enabled"));

        let absent_key_report = build_report(&feeds, &stanzas, &|_| None);
        assert!(absent_key_report.contains("demo — declared / present / key-absent / enabled"));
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
        let report = build_report(&[feed], &stanzas, &|_| None);
        assert!(report.contains("demo — declared / present / key-absent / disabled (paid — gated)"));
    }
}
