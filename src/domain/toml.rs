//! One bounded TOML subset parser (std only), shared by feeds, host config and profiles.
//!
//! Decision 0021: supports tables (`[section]`), bare keys, basic/literal and
//! multiline strings with escapes, booleans and arrays; rejects duplicate keys and
//! duplicate section headers, unknown syntax, trailing garbage and sections when the
//! caller declared none — one fail-closed rule for every caller.

use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(String),
    Bool(bool),
    Array(Vec<Value>),
}

/// One `key = value` line with the section it appeared in (`""` = top level).
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub section: String,
    pub key: String,
    pub value: Value,
    pub line: usize,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Document {
    entries: Vec<Entry>,
    sections: Vec<(String, usize)>,
}

impl Document {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Every table header encountered, with its line number (in file order).
    pub fn sections(&self) -> &[(String, usize)] {
        &self.sections
    }
}

pub fn parse(text: &str) -> Result<Document, String> {
    let mut parser = Parser::new(text);
    let mut entries = Vec::new();
    let mut sections = Vec::new();
    let mut seen_sections: BTreeSet<String> = BTreeSet::new();
    let mut seen_keys: BTreeSet<(String, String)> = BTreeSet::new();
    let mut section = String::new();

    loop {
        parser.skip_trivia();
        if parser.eof() {
            break;
        }
        let line = parser.line;
        if parser.peek() == Some(b'[') {
            parser.pos += 1;
            parser.skip_inline_ws();
            let name = parser.parse_key()?;
            parser.skip_inline_ws();
            if parser.peek() != Some(b']') {
                return Err(format!("line {line}: unterminated section header"));
            }
            parser.pos += 1;
            parser.end_of_line()?;
            if !seen_sections.insert(name.clone()) {
                return Err(format!("line {line}: duplicate section [{name}]"));
            }
            sections.push((name.clone(), line));
            section = name;
            continue;
        }
        let key = parser
            .parse_key()
            .map_err(|err| format!("line {line}: {err}"))?;
        parser.skip_inline_ws();
        if parser.peek() != Some(b'=') {
            return Err(format!("line {line}: expected '=' after key '{key}'"));
        }
        parser.pos += 1;
        let value = parser
            .parse_value()
            .map_err(|err| format!("line {line}: {err}"))?;
        parser.end_of_line()?;
        if !seen_keys.insert((section.clone(), key.clone())) {
            return Err(format!("line {line}: duplicate key '{key}'"));
        }
        entries.push(Entry {
            section: section.clone(),
            key,
            value,
            line,
        });
    }

    Ok(Document { entries, sections })
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            pos: 0,
            line: 1,
        }
    }

    fn eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        if b == b'\n' {
            self.line += 1;
        }
        Some(b)
    }

    /// Skip whitespace, newlines and comments.
    fn skip_trivia(&mut self) {
        loop {
            match self.peek() {
                Some(b) if b.is_ascii_whitespace() => {
                    self.bump();
                }
                Some(b'#') => {
                    while let Some(b) = self.peek() {
                        if b == b'\n' {
                            break;
                        }
                        self.pos += 1;
                    }
                }
                _ => break,
            }
        }
    }

    fn skip_inline_ws(&mut self) {
        while let Some(b' ') | Some(b'\t') = self.peek() {
            self.pos += 1;
        }
    }

    /// Consume the rest of the line: optional comment, then newline or EOF.
    fn end_of_line(&mut self) -> Result<(), String> {
        self.skip_inline_ws();
        if self.peek() == Some(b'#') {
            while let Some(b) = self.peek() {
                if b == b'\n' {
                    break;
                }
                self.pos += 1;
            }
        }
        match self.peek() {
            None => Ok(()),
            Some(b'\n') => {
                self.bump();
                Ok(())
            }
            Some(b'\r') => {
                self.pos += 1;
                if self.peek() == Some(b'\n') {
                    self.bump();
                }
                Ok(())
            }
            Some(_) => Err(format!(
                "line {}: unexpected trailing characters",
                self.line
            )),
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
            self.line += 1;
        } else if self.peek() == Some(b'\n') {
            self.bump();
        }
        let start = self.pos;
        while self.pos < self.bytes.len() {
            if self.bytes[self.pos..].starts_with(b"'''") {
                let value = self.text[start..self.pos].to_string();
                self.pos += 3;
                return Ok(Value::Str(value));
            }
            self.bump();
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
            self.line += 1;
        } else if self.peek() == Some(b'\n') {
            self.bump();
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
                                self.bump();
                            } else {
                                break;
                            }
                        }
                    } else {
                        out.push(self.parse_escape()?);
                    }
                }
                '\n' => {
                    self.line += 1;
                    out.push(ch);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sections_keys_strings_bools_and_arrays() {
        let doc = parse(
            "# comment\nid = \"x\"\n\n[pin]\nfoo = \"1.0\"\nbar = \"2.0\" # trailing\n\n[audit]\nignore = [\n  \"a\", # inline\n  \"b\",\n]\npaid = false\n",
        )
        .unwrap();
        let entries = doc.entries();
        assert_eq!(entries.len(), 5);
        assert_eq!(entries[0].section, "");
        assert_eq!(entries[0].key, "id");
        assert_eq!(entries[0].value, Value::Str("x".into()));
        assert_eq!(entries[1].section, "pin");
        assert_eq!(
            entries[3].value,
            Value::Array(vec![Value::Str("a".into()), Value::Str("b".into())])
        );
        assert_eq!(entries[4].value, Value::Bool(false));
        assert_eq!(entries[4].line, 13);
        assert_eq!(
            doc.sections(),
            &[("pin".to_string(), 4), ("audit".to_string(), 8)]
        );
    }

    #[test]
    fn parses_multiline_literal_and_escapes() {
        let doc = parse("key = '''\nline1\nline2'''\n").unwrap();
        assert_eq!(doc.entries()[0].value, Value::Str("line1\nline2".into()));
        let doc = parse("s = \"a\\tb\\n\\\"c\\\"\"\n").unwrap();
        assert_eq!(doc.entries()[0].value, Value::Str("a\tb\n\"c\"".into()));
        let doc = parse("s = 'literal \\n'\n").unwrap();
        assert_eq!(doc.entries()[0].value, Value::Str("literal \\n".into()));
    }

    #[test]
    fn rejects_duplicates_garbage_and_unknown_syntax() {
        assert!(parse("a = \"1\"\na = \"2\"\n").is_err());
        assert!(parse("[pin]\na = \"1\"\n[pin]\nb = \"2\"\n").is_err());
        assert!(parse("[pin]\n").is_ok());
        assert!(parse("id = \"a\" trailing\n").is_err());
        assert!(parse("[pin\n").is_err());
        assert!(parse("x = 1\n").is_err());
        assert!(parse("x = \"unterminated\n").is_err());
        assert!(parse("x = [\"a\"\n").is_err());
        // same key in two different sections is fine
        assert!(parse("[pin]\nx = \"a\"\n[channel]\nx = \"b\"\n").is_ok());
    }
}
