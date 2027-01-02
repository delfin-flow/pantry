//! Pure host-config model (`~/.config/pantry/config.toml`) and its schema parsing.
//!
//! ```toml
//! [audit]
//! ignore = ["~/.local/bin/pi", "kubectl"]   # items `pantry audit` stays quiet about
//! paths = ["~/opt-tools"]                    # extra audit scan dirs
//!
//! [pin]
//! missioncenter = "1.2.0"
//!
//! [channel]
//! filezilla = "acme-work"
//!
//! [profile]
//! active = ["base", "acme"]
//! ```
//!
//! Parsing uses the shared bounded TOML parser (`domain::toml`): duplicate keys,
//! unknown sections/keys and malformed values fail closed.

use std::path::{Path, PathBuf};

use crate::domain::toml::{self, Value};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Config {
    pub ignore: Vec<String>,
    /// Extra directories `pantry audit` scans (home-expanded `~`), appended to the defaults.
    pub scan_paths: Vec<String>,
    pub pins: Vec<(String, String)>,
    /// Per-package channel locks: package → Soar repository name (or "apt").
    pub channels: Vec<(String, String)>,
    /// Active profiles by id, in order — later entries override earlier ones.
    pub active_profiles: Vec<String>,
}

fn string_value(value: &Value) -> Result<String, String> {
    match value {
        Value::Str(text) => Ok(text.clone()),
        Value::Bool(_) | Value::Array(_) => Err(format!(
            "expected a quoted string, found `{}`",
            describe(value)
        )),
    }
}

fn string_array(value: &Value) -> Result<Vec<String>, String> {
    match value {
        Value::Array(items) => {
            let mut out = Vec::new();
            for item in items {
                out.push(
                    string_value(item).map_err(|_| "expected an array of strings".to_string())?,
                );
            }
            Ok(out)
        }
        other => Err(format!("expected an array, found `{}`", describe(other))),
    }
}

fn describe(value: &Value) -> String {
    match value {
        Value::Str(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Array(_) => "[...]".to_string(),
    }
}

pub fn parse(text: &str) -> Result<Config, String> {
    let doc = toml::parse(text)?;
    for (section, line) in doc.sections() {
        if !matches!(section.as_str(), "audit" | "pin" | "channel" | "profile") {
            return Err(format!("line {line}: unknown section [{section}]"));
        }
    }
    let mut config = Config::default();
    for entry in doc.entries() {
        let at = |err: String| format!("line {}: {err}", entry.line);
        match entry.section.as_str() {
            "audit" => match entry.key.as_str() {
                "ignore" => config.ignore = string_array(&entry.value).map_err(at)?,
                "paths" => config.scan_paths = string_array(&entry.value).map_err(at)?,
                other => return Err(at(format!("unknown key `{other}` in [audit]"))),
            },
            "pin" => {
                let version = string_value(&entry.value).map_err(at)?;
                if version.is_empty() || entry.key.is_empty() {
                    return Err(at("a pin needs a package name and a version".to_string()));
                }
                config.pins.push((entry.key.clone(), version));
            }
            "channel" => {
                let channel = string_value(&entry.value).map_err(at)?;
                if entry.key.is_empty() || channel.is_empty() {
                    return Err(at(
                        "a channel lock needs a package and a channel".to_string()
                    ));
                }
                config.channels.push((entry.key.clone(), channel));
            }
            "profile" => {
                if entry.key != "active" {
                    return Err(at(format!("unknown key `{}` in [profile]", entry.key)));
                }
                config.active_profiles = string_array(&entry.value).map_err(at)?;
            }
            "" => {
                return Err(at(format!("key `{}` outside a section", entry.key)));
            }
            other => return Err(at(format!("unknown section [{other}]"))),
        }
    }
    Ok(config)
}

/// Whether one `ignore` entry matches `path` (with `name` = its basename or app name).
pub fn entry_matches(entry: &str, path: &Path, name: &str, home: Option<&Path>) -> bool {
    let entry = entry.trim();
    if entry.is_empty() {
        return false;
    }
    if entry.starts_with('/') || entry.starts_with('~') {
        expand_home(entry, home).is_some_and(|expanded| expanded == path)
    } else {
        entry == name
            || path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|base| base == entry)
    }
}

/// `~/x` → `$HOME/x`; absolute paths pass through; anything else is `None`.
pub fn expand_home(entry: &str, home: Option<&Path>) -> Option<PathBuf> {
    if let Some(rest) = entry.strip_prefix("~/") {
        return home.map(|home| home.join(rest));
    }
    if entry == "~" {
        return home.map(Path::to_path_buf);
    }
    if entry.starts_with('/') {
        return Some(PathBuf::from(entry));
    }
    None
}

/// The example config `pantry config fresh` writes (also created by `pantry config open`).
pub const TEMPLATE: &str = "\
# pantry host config — hand-edited; `pantry config test` checks it.
#
# [audit] ignore  — items `pantry audit` stays quiet about: exact paths (~ expands to
#                   $HOME) or bare basenames of the file/app.
# [audit] paths   — extra directories `pantry audit` scans for unmanaged executables /
#                   AppImages (~ expands to $HOME), appended to the standard Debian dirs
#                   (~/.local/bin, ~/.local/sbin, ~/bin, /usr/local/bin, /usr/local/sbin).
# [pin]           — the version you want `pantry audit` to print in a migration command
#                   (`soar install <package>@<version>`, only when a channel carries it).
# [channel]        — lock a package to one channel: a Soar repository name, or \"apt\"
#                   (default: the precedence order picks the repository).
# [profile] active — shared profiles by id (later entries win on conflicts); profiles live
#                   in ~/.config/pantry/profiles/<id>.toml or come installed by a Soar
#                   channel package (share/pantry/profiles/<id>.toml). See `pantry profile`.
#
# Example:
#   [audit]
#   ignore = [\"~/.local/bin/pi\", \"kubectl\"]
#   paths = [\"~/opt-tools\"]
#
#   [pin]
#   missioncenter = \"1.2.0\"
#
#   [channel]
#   filezilla = \"acme-work\"
#
#   [profile]
#   active = [\"acme\"]

[audit]
ignore = []
paths = []

[pin]

[channel]

[profile]
active = []
";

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
        let pin = |name: &str| {
            config
                .pins
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(pin("missioncenter"), Some("1.2.0"));
        assert_eq!(pin("processing"), Some("4.5.8"));
        assert_eq!(pin("filezilla"), None);
    }

    #[test]
    fn parses_audit_scan_paths() {
        let config = parse("[audit]\npaths = [\"~/opt-tools\", \"/opt/vendor/bin\"]\n").unwrap();
        assert_eq!(
            config.scan_paths,
            vec!["~/opt-tools".to_string(), "/opt/vendor/bin".to_string()]
        );
        assert!(config.ignore.is_empty());
        assert!(parse("[audit]\npaths = \"x\"\n").is_err());
    }

    #[test]
    fn parses_channel_locks() {
        let config =
            parse("[channel]\nfilezilla = \"acme-work\"\ntor-browser = \"apt\"\n").unwrap();
        assert_eq!(
            config.channels,
            vec![
                ("filezilla".to_string(), "acme-work".to_string()),
                ("tor-browser".to_string(), "apt".to_string())
            ]
        );
        assert!(parse("[channel]\nfoo = 1\n").is_err());
    }

    #[test]
    fn parses_active_profiles_in_order() {
        let config = parse("[profile]\nactive = [\"base\", \"acme\"]\n").unwrap();
        assert_eq!(
            config.active_profiles,
            vec!["base".to_string(), "acme".to_string()]
        );
        assert!(parse("[profile]\nother = []\n").is_err());
    }

    #[test]
    fn empty_and_missing_sections_are_fine() {
        assert_eq!(parse("").unwrap(), Config::default());
        assert_eq!(parse("[audit]\n").unwrap(), Config::default());
        let config = parse("[audit]\nignore = []\n").unwrap();
        assert!(config.ignore.is_empty());
        assert!(parse(TEMPLATE).is_ok(), "the example config must parse");
    }

    #[test]
    fn rejects_malformed_and_duplicate_input() {
        assert!(parse("[audit]\nignore = [\"a\"\n").is_err());
        assert!(parse("[audit]\nother = \"x\"\n").is_err());
        assert!(parse("[nope]\n").is_err());
        assert!(parse("x = \"1\"\n").is_err());
        assert!(parse("[pin]\nfoo = 1\n").is_err());
        // duplicate keys now fail closed uniformly (shared TOML parser)
        assert!(parse("[pin]\nfoo = \"1\"\nfoo = \"2\"\n").is_err());
        assert!(parse("[audit]\nignore = []\nignore = []\n").is_err());
    }

    #[test]
    fn ignore_matches_paths_and_basenames() {
        let home = Path::new("/home/x");
        assert!(entry_matches(
            "/opt/tor-browser",
            Path::new("/opt/tor-browser"),
            "tor-browser",
            Some(home)
        ));
        assert!(entry_matches(
            "kubectl",
            Path::new("/home/x/.local/bin/kubectl"),
            "kubectl",
            Some(home)
        ));
        assert!(!entry_matches(
            "/opt/tor-browser",
            Path::new("/opt/other"),
            "other",
            Some(home)
        ));
        assert!(entry_matches(
            "~/.local/bin/pi",
            Path::new("/home/x/.local/bin/pi"),
            "pi",
            Some(home)
        ));
        assert!(entry_matches(
            "kubectl",
            Path::new("/opt/kubectl"),
            "kubectl2",
            Some(home)
        ));
    }

    #[test]
    fn expands_home_paths() {
        let home = Path::new("/home/x");
        assert_eq!(
            expand_home("~/opt-tools", Some(home)),
            Some(PathBuf::from("/home/x/opt-tools"))
        );
        assert_eq!(expand_home("~", Some(home)), Some(PathBuf::from("/home/x")));
        assert_eq!(expand_home("/abs", Some(home)), Some(PathBuf::from("/abs")));
        assert_eq!(expand_home("relative", Some(home)), None);
        assert_eq!(expand_home("~/x", None), None);
    }
}
