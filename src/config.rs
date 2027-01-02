//! Pantry's own host config: `~/.config/pantry/config.toml` (`$XDG_CONFIG_HOME/pantry/`).
//!
//! Hand-edited only — no command writes it. Three things live here:
//!
//! ```toml
//! [audit]
//! ignore = ["~/.local/bin/pi", "kubectl"]   # items `pantry audit` stays quiet about
//!
//! [pin]
//! missioncenter = "1.2.0"                    # version to ask for in the audit's migration command
//!
//! [channel]
//! filezilla = "acme-work"                    # lock a package to one Soar repository (or "apt")
//!
//! [profile]
//! active = ["base", "acme"]                 # shared profiles, later entries override earlier
//! ```
//!
//! Ignore entries are exact paths (`~/` expands to `$HOME`) or bare names (the item's basename).
//! A missing file is an empty config; a malformed one is an error, like a broken feed registry.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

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

/// Whether one `ignore` entry matches `path` (with `name` = its basename or app name).
pub(crate) fn entry_matches(entry: &str, path: &Path, name: &str) -> bool {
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

pub(crate) fn parse_string_value(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return Err(format!("expected a quoted string, found `{raw}`"));
    };
    if inner.contains('"') {
        return Err(format!("unexpected quote inside `{raw}`"));
    }
    Ok(inner.to_string())
}

pub(crate) fn parse_string_array(raw: &str) -> Result<Vec<String>, String> {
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
            if !matches!(section.as_str(), "audit" | "pin" | "channel" | "profile") {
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
            "audit" => match key {
                "ignore" => config.ignore = parse_string_array(value).map_err(at)?,
                "paths" => config.scan_paths = parse_string_array(value).map_err(at)?,
                other => return Err(at(format!("unknown key `{other}` in [audit]"))),
            },
            "pin" => {
                let version = parse_string_value(value).map_err(at)?;
                if version.is_empty() || key.is_empty() {
                    return Err(at("a pin needs a package name and a version".to_string()));
                }
                config.pins.push((key.to_string(), version));
            }
            "channel" => {
                let channel = parse_string_value(value).map_err(at)?;
                if key.is_empty() || channel.is_empty() {
                    return Err(at(
                        "a channel lock needs a package and a channel".to_string()
                    ));
                }
                config.channels.push((key.to_string(), channel));
            }
            "profile" => {
                if key != "active" {
                    return Err(at(format!("unknown key `{key}` in [profile]")));
                }
                config.active_profiles = parse_string_array(value).map_err(at)?;
            }
            _ => return Err(at(format!("key `{key}` outside a section"))),
        }
    }
    Ok(config)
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

pub enum FreshOutcome {
    Written,
    Replaced,
    Exists,
}

/// Write the example config to `path`. Refuses to overwrite an existing file unless
/// `force` is given, in which case the old file is kept as `<path>.bak`.
pub fn write_fresh(path: &Path, force: bool) -> Result<FreshOutcome, String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
    }
    let existed = path.exists();
    if existed && !force {
        return Ok(FreshOutcome::Exists);
    }
    if existed {
        let backup = PathBuf::from(format!("{}.bak", path.display()));
        std::fs::copy(path, &backup).map_err(|err| {
            format!(
                "cannot back up {} to {}: {err}",
                path.display(),
                backup.display()
            )
        })?;
    }
    std::fs::write(path, TEMPLATE)
        .map_err(|err| format!("cannot write {}: {err}", path.display()))?;
    Ok(if existed {
        FreshOutcome::Replaced
    } else {
        FreshOutcome::Written
    })
}

/// Open the config in `$VISUAL`/`$EDITOR` (or `xdg-open`, else print the path), creating
/// the example config first when there is none.
fn open_file(path: &Path) -> Result<ExitCode, String> {
    if !path.exists() {
        write_fresh(path, false)?;
        println!("config: created {}", path.display());
    }
    let editor = std::env::var("VISUAL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            std::env::var("EDITOR")
                .ok()
                .filter(|v| !v.trim().is_empty())
        });
    if let Some(editor) = editor {
        let mut parts = editor.split_whitespace();
        let program = parts.next().unwrap_or("vi");
        let status = Command::new(program)
            .args(parts)
            .arg(path)
            .status()
            .map_err(|err| format!("cannot run editor '{editor}': {err}"))?;
        return Ok(if status.success() {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        });
    }
    if let Ok(status) = Command::new("xdg-open").arg(path).status() {
        if status.success() {
            return Ok(ExitCode::SUCCESS);
        }
    }
    println!("config: {}", path.display());
    Ok(ExitCode::SUCCESS)
}

fn unexpected(extra: &str, usage: &str) -> ExitCode {
    eprintln!("error: unexpected argument '{extra}'");
    eprintln!("hint: run 'pantry config --help'");
    eprintln!("usage: {usage}");
    ExitCode::from(2)
}

/// `pantry config <test|fresh|open>`.
pub fn command(args: &[String]) -> ExitCode {
    let Some(action) = args.first().map(String::as_str) else {
        eprintln!("error: missing config action");
        eprintln!("hint: run 'pantry config --help'");
        eprintln!("usage: pantry config <test|fresh|open>");
        return ExitCode::from(2);
    };
    if crate::help_requested(args) {
        print!("{}", crate::HELP_CONFIG);
        return ExitCode::SUCCESS;
    }
    let rest = &args[1..];
    match action {
        "test" => {
            if let Some(extra) = rest.iter().find(|a| a.as_str() != "--") {
                return unexpected(extra, "pantry config test");
            }
            let Some(path) = path() else {
                eprintln!("error: HOME and XDG_CONFIG_HOME are unset");
                return ExitCode::from(1);
            };
            match load() {
                Ok(config) => {
                    if path.exists() {
                        println!(
                            "config ok: {} ({} ignored, {} pin(s), {} channel(s), {} profile(s))",
                            path.display(),
                            config.ignore.len(),
                            config.pins.len(),
                            config.channels.len(),
                            config.active_profiles.len()
                        );
                    } else {
                        println!("config ok: no file at {} (defaults)", path.display());
                    }
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    eprintln!("hint: run 'pantry config fresh' to write the example config, or 'pantry config open' to edit it");
                    ExitCode::from(1)
                }
            }
        }
        "fresh" => {
            let force = rest.iter().any(|a| a == "--force");
            if let Some(extra) = rest
                .iter()
                .find(|a| a.as_str() != "--force" && a.as_str() != "--")
            {
                return unexpected(extra, "pantry config fresh [--force]");
            }
            let Some(path) = path() else {
                eprintln!("error: HOME and XDG_CONFIG_HOME are unset");
                return ExitCode::from(1);
            };
            match write_fresh(&path, force) {
                Ok(FreshOutcome::Written) => {
                    println!("config: wrote {}", path.display());
                    ExitCode::SUCCESS
                }
                Ok(FreshOutcome::Replaced) => {
                    println!(
                        "config: wrote {} (old file kept as {}.bak)",
                        path.display(),
                        path.display()
                    );
                    ExitCode::SUCCESS
                }
                Ok(FreshOutcome::Exists) => {
                    eprintln!("error: {} already exists", path.display());
                    eprintln!("hint: run 'pantry config fresh --force' to replace it (kept as .bak), or 'pantry config open' to edit it");
                    ExitCode::from(1)
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::from(1)
                }
            }
        }
        "open" => {
            if let Some(extra) = rest.iter().find(|a| a.as_str() != "--") {
                return unexpected(extra, "pantry config open");
            }
            let Some(path) = path() else {
                eprintln!("error: HOME and XDG_CONFIG_HOME are unset");
                return ExitCode::from(1);
            };
            match open_file(&path) {
                Ok(code) => code,
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::from(1)
                }
            }
        }
        other => {
            eprintln!("error: unknown config action '{other}'");
            eprintln!("hint: run 'pantry config --help'");
            eprintln!("usage: pantry config <test|fresh|open>");
            ExitCode::from(2)
        }
    }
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
    fn fresh_writes_the_example_and_refuses_to_clobber() {
        let dir = std::env::temp_dir().join(format!("pantry-config-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("pantry/config.toml");

        assert!(matches!(
            write_fresh(&path, false).unwrap(),
            FreshOutcome::Written
        ));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(parse(&text).is_ok(), "the example config must parse");
        assert!(text.contains("pantry config test"));
        assert!(text.contains("[audit]"));
        assert!(text.contains("[pin]"));

        std::fs::write(&path, "[audit]\nignore = [\"x\"]\n").unwrap();
        assert!(matches!(
            write_fresh(&path, false).unwrap(),
            FreshOutcome::Exists
        ));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[audit]\nignore = [\"x\"]\n"
        );

        assert!(matches!(
            write_fresh(&path, true).unwrap(),
            FreshOutcome::Replaced
        ));
        assert!(std::fs::read_to_string(format!("{}.bak", path.display()))
            .unwrap()
            .contains("ignore = [\"x\"]"));
        assert!(parse(&std::fs::read_to_string(&path).unwrap()).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ignore_matches_paths_and_basenames() {
        let policy = crate::profile::Policy {
            ignore: vec!["/opt/tor-browser".to_string(), "kubectl".to_string()],
            ..Default::default()
        };
        assert!(policy.is_ignored(Path::new("/opt/tor-browser"), "tor-browser"));
        assert!(policy.is_ignored(Path::new("/home/x/.local/bin/kubectl"), "kubectl"));
        assert!(!policy.is_ignored(Path::new("/opt/other"), "other"));
        assert!(policy.is_ignored(Path::new("/opt/kubectl"), "kubectl2"));
    }
}
