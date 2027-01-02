//! Fail-closed minimal JSON reader (std only) for the `soar ... -j` outputs.
//!
//! Decision 0003 / 0021: the parser is a strict subset — it validates the whole
//! document (objects, arrays, strings with escapes including `\uXXXX`, numbers,
//! booleans, null), rejects trailing garbage and truncation, and never guesses.
//! Field lookup is a parsed-object lookup, never a substring search of the text.

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(String),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// The value of `field` on an object (first occurrence — duplicates are rejected
    /// at parse time).
    pub fn field(&self, field: &str) -> Option<&Json> {
        match self {
            Json::Object(entries) => entries
                .iter()
                .find(|(key, _)| key == field)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }
}

/// Parse a complete JSON document; trailing non-whitespace is an error.
pub fn parse(text: &str) -> Result<Json, String> {
    let mut parser = Parser::new(text);
    let value = parser.parse_value()?;
    parser.skip_ws();
    if !parser.eof() {
        return Err(format!("unexpected trailing input at byte {}", parser.pos));
    }
    Ok(value)
}

/// Parse the top-level `{"items":[...]}` document the `soar ... -j` commands emit.
/// Requires an object whose `items` field is an array of objects.
pub fn parse_items(text: &str) -> Result<Vec<Json>, String> {
    let doc = parse(text)?;
    let Json::Object(_) = &doc else {
        return Err("expected a JSON object at the top level".into());
    };
    let Some(items) = doc.field("items") else {
        return Err("missing \"items\" field".into());
    };
    let Some(array) = items.as_array() else {
        return Err("\"items\" must be an array".into());
    };
    if !array.iter().all(|item| matches!(item, Json::Object(_))) {
        return Err("\"items\" must contain objects".into());
    }
    Ok(array.to_vec())
}

/// A required string field of an item object.
pub fn required_string(item: &Json, field: &str) -> Result<String, String> {
    match item.field(field) {
        Some(Json::Str(value)) => Ok(value.clone()),
        Some(_) => Err(format!("field \"{field}\" must be a string")),
        None => Err(format!("missing string field \"{field}\"")),
    }
}

/// An optional string field of an item object (`None` when absent or not a string).
pub fn optional_string(item: &Json, field: &str) -> Option<String> {
    item.field(field).and_then(Json::as_str).map(String::from)
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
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

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn expect_literal(&mut self, literal: &str) -> Result<(), String> {
        if self.text[self.pos..].starts_with(literal) {
            self.pos += literal.len();
            Ok(())
        } else {
            Err(format!("expected '{literal}' at byte {}", self.pos))
        }
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        self.skip_ws();
        match self.peek() {
            None => Err("unexpected end of input".into()),
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(Json::Str),
            Some(b't') => {
                self.expect_literal("true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.expect_literal("false")?;
                Ok(Json::Bool(false))
            }
            Some(b'n') => {
                self.expect_literal("null")?;
                Ok(Json::Null)
            }
            Some(b'-') | Some(b'0'..=b'9') => self.parse_number(),
            Some(other) => Err(format!(
                "unexpected character '{}' at byte {}",
                other as char, self.pos
            )),
        }
    }

    fn parse_object(&mut self) -> Result<Json, String> {
        self.pos += 1; // {
        let mut entries: Vec<(String, Json)> = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(format!("expected a string key at byte {}", self.pos));
            }
            let key = self.parse_string()?;
            if entries.iter().any(|(existing, _)| existing == &key) {
                return Err(format!("duplicate key \"{key}\""));
            }
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' at byte {}", self.pos));
            }
            self.pos += 1;
            let value = self.parse_value()?;
            entries.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Object(entries));
                }
                _ => return Err(format!("expected ',' or '}}' at byte {}", self.pos)),
            }
        }
    }

    fn parse_array(&mut self) -> Result<Json, String> {
        self.pos += 1; // [
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Array(items));
                }
                _ => return Err(format!("expected ',' or ']' at byte {}", self.pos)),
            }
        }
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digit_start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == digit_start {
            return Err(format!("invalid number at byte {start}"));
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let frac_start = self.pos;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.pos == frac_start {
                return Err(format!("invalid number at byte {start}"));
            }
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            let exp_start = self.pos;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.pos == exp_start {
                return Err(format!("invalid number at byte {start}"));
            }
        }
        Ok(Json::Number(self.text[start..self.pos].to_string()))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1; // opening quote
        let mut out = String::new();
        loop {
            let Some(ch) = self.text[self.pos..].chars().next() else {
                return Err("unterminated string".into());
            };
            self.pos += ch.len_utf8();
            match ch {
                '"' => return Ok(out),
                '\\' => {
                    let Some(esc) = self.text[self.pos..].chars().next() else {
                        return Err("unterminated escape".into());
                    };
                    self.pos += esc.len_utf8();
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{0008}'),
                        'f' => out.push('\u{000c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let code = self.read_hex4()?;
                            let ch = if (0xD800..=0xDBFF).contains(&code) {
                                // high surrogate: must be followed by \uXXXX low surrogate
                                if !self.text[self.pos..].starts_with("\\u") {
                                    return Err("unpaired high surrogate".into());
                                }
                                self.pos += 2;
                                let low = self.read_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err("invalid low surrogate".into());
                                }
                                let combined = 0x10000 + (((code - 0xD800) << 10) | (low - 0xDC00));
                                char::from_u32(combined)
                                    .ok_or_else(|| "invalid surrogate pair".to_string())?
                            } else if (0xDC00..=0xDFFF).contains(&code) {
                                return Err("unpaired low surrogate".into());
                            } else {
                                char::from_u32(code)
                                    .ok_or_else(|| "invalid unicode escape".to_string())?
                            };
                            out.push(ch);
                        }
                        other => return Err(format!("unsupported escape '\\{other}'")),
                    }
                }
                c if (c as u32) < 0x20 => return Err("control character in string".into()),
                other => out.push(other),
            }
        }
    }

    fn read_hex4(&mut self) -> Result<u32, String> {
        let end = self.pos + 4;
        if end > self.bytes.len() {
            return Err("truncated \\u escape".into());
        }
        let hex = &self.text[self.pos..end];
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("invalid \\u escape '{hex}'"));
        }
        self.pos = end;
        u32::from_str_radix(hex, 16).map_err(|_| format!("invalid \\u escape '{hex}'"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_items_and_ignores_braces_inside_strings() {
        let text = r#"{"items":[{"name":"a","note":"has } and { braces","repo":"pantry"},{"name":"b","repo":"soarpkgs"}],"total":2}"#;
        let items = parse_items(text).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(required_string(&items[0], "name").unwrap(), "a");
        assert_eq!(
            required_string(&items[0], "note").unwrap(),
            "has } and { braces"
        );
        assert_eq!(required_string(&items[1], "repo").unwrap(), "soarpkgs");
    }

    #[test]
    fn decodes_escapes_including_unicode_and_surrogates() {
        let text = r#"{"items":[{"name":"with \"quote\" and \\ slash","repo":"a\u0062c","note":"caf\u00e9 \ud83d\ude00"}]}"#;
        let items = parse_items(text).unwrap();
        assert_eq!(
            required_string(&items[0], "name").unwrap(),
            "with \"quote\" and \\ slash"
        );
        assert_eq!(required_string(&items[0], "repo").unwrap(), "abc");
        assert_eq!(required_string(&items[0], "note").unwrap(), "café 😀");
    }

    #[test]
    fn field_lookup_does_not_match_text_inside_string_values() {
        let item = parse(r#"{"note":"\"repo\":\"evil\"","repo":"real"}"#).unwrap();
        assert_eq!(required_string(&item, "repo").unwrap(), "real");
        assert_eq!(optional_string(&item, "missing"), None);
    }

    #[test]
    fn fails_closed_on_malformed_or_truncated_input() {
        // truncated array (previously silently returned partial items)
        assert!(parse_items(r#"{"items":[{"name":"a","repo":"r","version":"1"}"#).is_err());
        // trailing garbage
        assert!(parse_items(r#"{"items":[]} garbage"#).is_err());
        // missing items / wrong type
        assert!(parse_items(r#"{"total":0}"#).is_err());
        assert!(parse_items(r#"{"items":{}}"#).is_err());
        assert!(parse_items(r#"{"items":[1,2]}"#).is_err());
        // malformed strings and escapes
        assert!(parse(r#"{"name":"unterminated}"#).is_err());
        assert!(parse(r#"{"name":"bad \q escape"}"#).is_err());
        assert!(parse(r#"{"name":"short \u12"}"#).is_err());
        assert!(parse(r#"{"name":"\ud83d alone"}"#).is_err());
        // duplicate object keys
        assert!(parse(r#"{"a":"1","a":"2"}"#).is_err());
        // no json at all
        assert!(parse_items("no json here").is_err());
        assert!(parse("").is_err());
    }

    #[test]
    fn handles_empty_items_and_null_values() {
        assert_eq!(parse_items(r#"{"items":[],"total":0}"#).unwrap().len(), 0);
        let item = parse(r#"{"name":"x","repo":null}"#).unwrap();
        assert_eq!(optional_string(&item, "repo"), None);
        assert!(required_string(&item, "repo").is_err());
    }
}
