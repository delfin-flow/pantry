//! Minimal JSON reading for the `soar ... -j` outputs (std only, no dependency).

/// The objects inside the top-level `"items":[...]` array of `soar query -j` output.
pub fn json_items(text: &str) -> Option<Vec<String>> {
    let start = text.find("\"items\"")?;
    let rest = &text[start..];
    let open = rest.find('[')?;
    let bytes = rest.as_bytes();
    let mut i = open + 1;
    let mut items = Vec::new();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut item_start: Option<usize> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
        } else {
            match b {
                b'"' => in_string = true,
                b'{' => {
                    if depth == 0 {
                        item_start = Some(i);
                    }
                    depth += 1;
                }
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        if let Some(s) = item_start.take() {
                            items.push(rest[s..=i].to_string());
                        }
                    }
                }
                b']' if depth == 0 => break,
                _ => {}
            }
        }
        i += 1;
    }
    Some(items)
}

pub fn json_string_field(item: &str, field: &str) -> Option<String> {
    let needle = format!("\"{field}\"");
    let at = item.find(&needle)?;
    let rest = &item[at + needle.len()..];
    let rest = rest.trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next()?),
            '"' => return Some(out),
            other => out.push(other),
        }
    }
    None
}

