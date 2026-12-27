//! Pantry's own host config: `~/.config/pantry/config.toml` (`$XDG_CONFIG_HOME/pantry/`).
//!
//! Hand-edited only — no command writes it. Two things live here:
//!
//! ```toml
//! [audit]
//! ignore = ["~/.local/bin/pi", "kubectl"]   # items `pantry audit` stays quiet about
//!
//! [pin]
//! missioncenter = "1.2.0"                    # version to ask for in the audit's migration command
//! ```
//!
//! Ignore entries are exact paths (`~/` expands to `$HOME`) or bare names (the item's basename).
//! A missing file is an empty config; a malformed one is an error, like a broken feed registry.

use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Config {
    pub ignore: Vec<String>,
    pub pins: Vec<(String, String)>,
}

impl Config {
    /// Whether `path` (with `name` = its basename or app name) is ignored by config.
    pub fn is_ignored(&self, path: &Path, name: &str) -> bool {
        self.ignore.iter().any(|entry| {
            let entry = entry.trim();
            if entry.is_empty() {
                return false;
            }
            if entry.starts_with('/') || entry.starts_with('~') {
                expand_home(entry).is_some_and(|expanded| expanded == path)
            } else {
                entry == name
                    || path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|base| base == entry)
            }
        })
    }

    /// The desired version for `package`, if `[pin]` names one.
    pub fn pin(&self, package: &str) -> Option<&str> {
        self.pins
            .iter()
            .find(|(name, _)| name == package)
            .map(|(_, version)| version.as_str())
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

/// `~/x` → `$HOME/x`; absolute paths pass through; anything else is `None`.
pub fn expand_home(entry: &str) -> Option<PathBuf> {
    if let Some(rest) = entry.strip_prefix("~/") {
        return home().map(|home| home.join(rest));
    }
    if entry == "~" {
        return home();
    }
    if entry.starts_with('/') {
        return Some(PathBuf::from(entry));
    }
    None
}

/// The config file path: `$XDG_CONFIG_HOME/pantry/config.toml`, or `~/.config/pantry/config.toml`.
pub fn path() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir).join("pantry").join("config.toml"));
    }
    home().map(|home| home.join(".config").join("pantry").join("config.toml"))
}

/// Loads the config; a missing file is the empty config.
pub fn load() -> Result<Config, String> {
    let Some(path) = path() else {
        return Ok(Config::default());
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(err) => return Err(format!("cannot read {}: {err}", path.display())),
    };
    parse(&text).map_err(|err| format!("{}: {err}", path.display()))
}

fn parse_string_value(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return Err(format!("expected a quoted string, found `{raw}`"));
    };
    if inner.contains('"') {
        return Err(format!("unexpected quote inside `{raw}`"));
    }
    Ok(inner.to_string())
}

fn parse_string_array(raw: &str) -> Result<Vec<String>, String> {
    let raw = raw.trim();
    let Some(inner) = raw.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return Err(format!("expected an array, found `{raw}`"));
    };
    let mut out = Vec::new();
    let mut rest = inner.trim();
    while !rest.is_empty() {
        let Some(after_open) = rest.strip_prefix('"') else {
            return Err(format!("expected a quoted string in `{raw}`"));
        };
        let Some(close) = after_open.find('"') else {
            return Err(format!("unterminated string in `{raw}`"));
        };
        out.push(after_open[..close].to_string());
        rest = after_open[close + 1..].trim_start();
        if let Some(more) = rest.strip_prefix(',') {
            rest = more.trim_start();
        } else if !rest.is_empty() {
            return Err(format!("expected ',' in `{raw}`"));
        }
    }
    Ok(out)
}

fn parse(text: &str) -> Result<Config, String> {
    let mut config = Config::default();
    let mut section = String::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let Some(name) = rest.strip_suffix(']') else {
                return Err(format!("line {}: unterminated section header", index + 1));
            };
            section = name.trim().to_string();
            if !matches!(section.as_str(), "audit" | "pin") {
                return Err(format!("line {}: unknown section [{section}]", index + 1));
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("line {}: expected `key = value`", index + 1));
        };
        let key = key.trim();
        let value = value.trim();
        let at = |err: String| format!("line {}: {err}", index + 1);
        match section.as_str() {
            "audit" => {
                if key != "ignore" {
                    return Err(at(format!("unknown key `{key}` in [audit]")));
                }
                config.ignore = parse_string_array(value).map_err(at)?;
            }
            "pin" => {
                let version = parse_string_value(value).map_err(at)?;
                if version.is_empty() || key.is_empty() {
                    return Err(at("a pin needs a package name and a version".to_string()));
                }
                config.pins.push((key.to_string(), version));
            }
            _ => return Err(at(format!("key `{key}` outside a section"))),
        }
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ignore_and_pins() {
        let text = r#"
# comment
[audit]
ignore = ["~/.local/bin/pi", "kubectl"]

[pin]
missioncenter = "1.2.0"
processing = "4.5.8"
"#;
        let config = parse(text).unwrap();
        assert_eq!(config.ignore, vec!["~/.local/bin/pi", "kubectl"]);
        assert_eq!(config.pin("missioncenter"), Some("1.2.0"));
        assert_eq!(config.pin("processing"), Some("4.5.8"));
        assert_eq!(config.pin("filezilla"), None);
    }

    #[test]
    fn empty_and_missing_sections_are_fine() {
        assert_eq!(parse("").unwrap(), Config::default());
        assert_eq!(parse("[audit]\n").unwrap(), Config::default());
        let config = parse("[audit]\nignore = []\n").unwrap();
        assert!(config.ignore.is_empty());
    }

    #[test]
    fn rejects_malformed_input() {
        assert!(parse("[audit]\nignore = [\"a\"\n").is_err());
        assert!(parse("[audit]\nother = \"x\"\n").is_err());
        assert!(parse("[nope]\n").is_err());
        assert!(parse("x = \"1\"\n").is_err());
        assert!(parse("[pin]\nfoo = 1\n").is_err());
    }

    #[test]
    fn ignore_matches_paths_and_basenames() {
        let config = Config {
            ignore: vec!["/opt/tor-browser".to_string(), "kubectl".to_string()],
            pins: vec![],
        };
        assert!(config.is_ignored(Path::new("/opt/tor-browser"), "tor-browser"));
        assert!(config.is_ignored(Path::new("/home/x/.local/bin/kubectl"), "kubectl"));
        assert!(!config.is_ignored(Path::new("/opt/other"), "other"));
        assert!(config.is_ignored(Path::new("/opt/kubectl"), "kubectl2"));
    }
}
