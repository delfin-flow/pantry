//! Pure audit model: item kinds, candidate name derivation, request/issue links and
//! the migration suggestion for an unmanaged item. Scanning and reporting live in the
//! audit component.

use std::path::{Path, PathBuf};

use crate::domain::profile::Policy;

/// The github repository that owns the issue templates and the release channel.
pub const REPO: &str = "delfin-flow/pantry";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    AppImage,
    OptDir,
    DesktopEntry,
    Executable,
}

impl Kind {
    pub fn group(self) -> &'static str {
        match self {
            Kind::AppImage => "AppImages",
            Kind::OptDir => "/opt",
            Kind::DesktopEntry => "Desktop entries",
            Kind::Executable => "Unmanaged executables",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Item {
    pub kind: Kind,
    pub path: PathBuf,
    pub label: String,
    pub candidates: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoarMatch {
    pub name: String,
    pub repos: Vec<String>,
    pub versions: Vec<String>,
}

/// `~/…` display for paths under `home`; absolute otherwise.
pub fn display(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rel) if !rel.as_os_str().is_empty() => format!("~/{}", rel.display()),
        _ => path.display().to_string(),
    }
}

/// AppImage magic: ELF header plus the `AI\x01`/`AI\x02` marker at offset 8.
pub fn is_appimage_magic(head: &[u8]) -> bool {
    head.len() >= 11
        && &head[0..4] == b"\x7fELF"
        && &head[8..10] == b"AI"
        && matches!(head[10], 0x01 | 0x02)
}

/// Candidate package names from a file/app label: lowercase tokens with version and arch
/// noise dropped, joined with `-` (and without separators as a second spelling).
pub fn name_candidates(raw: &str) -> Vec<String> {
    let lower = raw.trim().to_lowercase();
    let trimmed = lower
        .strip_suffix(".appimage")
        .or_else(|| lower.strip_suffix(".desktop"))
        .unwrap_or(&lower)
        .to_string();
    let tokens: Vec<&str> = trimmed
        .split(['-', '_', ' ', '.'])
        .filter(|t| !t.is_empty())
        .filter(|t| !is_noise_token(t))
        .collect();
    let mut candidates: Vec<String> = Vec::new();
    let mut push = |value: String| {
        if !value.is_empty() && !candidates.contains(&value) {
            candidates.push(value);
        }
    };
    if tokens.is_empty() {
        push(trimmed.clone());
    } else {
        push(tokens.join("-"));
        push(tokens.join(""));
        if tokens.len() == 1 {
            // `filezilla3` → `filezilla` when a version-ish digit suffix is attached
            let no_digits = trimmed
                .trim_end_matches(|c: char| c.is_ascii_digit())
                .to_string();
            if !no_digits.is_empty() && no_digits != trimmed {
                push(no_digits);
            }
        }
    }
    candidates
}

fn is_noise_token(token: &str) -> bool {
    let token = token.trim_start_matches('v');
    let versionish = !token.is_empty()
        && token
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
    if versionish {
        return true;
    }
    matches!(
        token,
        "appimage"
            | "bin"
            | "linux"
            | "anylinux"
            | "portable"
            | "x86"
            | "64"
            | "x8664"
            | "amd64"
            | "aarch64"
            | "arm64"
            | "armhf"
            | "i386"
            | "i686"
            | "static"
            | "glibc"
            | "musl"
    ) || token == "x86_64"
}

/// Parse a `.desktop` file's `Name=` and `Exec=` first absolute command token.
pub fn desktop_exec(text: &str) -> Option<(String, Option<String>)> {
    let mut name: Option<String> = None;
    let mut exec: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("Name=") {
            if name.is_none() {
                name = Some(value.trim().to_string());
            }
        } else if let Some(value) = line.strip_prefix("Exec=") {
            if exec.is_none() {
                exec = Some(value.trim().to_string());
            }
        }
    }
    let command = first_absolute_token(&exec?)?;
    Some((name.unwrap_or_default(), Some(command)))
}

pub fn first_absolute_token(exec: &str) -> Option<String> {
    let mut chars = exec.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        let mut token = String::new();
        if c == '"' || c == '\'' {
            let quote = c;
            chars.next();
            for ch in chars.by_ref() {
                if ch == quote {
                    break;
                }
                token.push(ch);
            }
        } else {
            while let Some(&ch) = chars.peek() {
                if ch.is_whitespace() {
                    break;
                }
                token.push(ch);
                chars.next();
            }
        }
        if token.starts_with('/') {
            return Some(token);
        }
    }
    None
}

pub fn percent_encode(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn issue_url(template: &str, title: &str, body: &str) -> String {
    format!(
        "https://github.com/{REPO}/issues/new?template={template}&title={}&body={}",
        percent_encode(title),
        percent_encode(body)
    )
}

pub fn request_title(item: &Item) -> String {
    format!("package request: {}", item.label)
}

pub fn request_body(item: &Item) -> String {
    format!(
        "App: {}\nDetected path: {}\nKind: {}\nCandidates tried: {}\n",
        item.label,
        item.path.display(),
        item.kind.group(),
        item.candidates.join(", ")
    )
}

/// The compact request link printed on the item line (title only; the form asks the rest).
pub fn request_url(item: &Item) -> String {
    format!(
        "https://github.com/{REPO}/issues/new?template=package-request.yml&title={}",
        percent_encode(&request_title(item))
    )
}

/// The full link (with the detection details in the body), printed under `--verbose`.
pub fn request_url_full(item: &Item) -> String {
    issue_url(
        "package-request.yml",
        &request_title(item),
        &request_body(item),
    )
}

pub fn wrong_match_url(item: &Item, matched: &SoarMatch) -> String {
    let title = format!("audit suggestion: {} matched {}", item.label, matched.name);
    let body = format!(
        "Detected path: {}\nKind: {}\nSuggested package: {} (repos: {})\nCandidates tried: {}\n",
        item.path.display(),
        item.kind.group(),
        matched.name,
        matched.repos.join(", "),
        item.candidates.join(", ")
    );
    issue_url("audit-suggestion.yml", &title, &body)
}

/// The migration suggestion for one item: the pinned install command, a pin-missing
/// note plus request link, a plain install command, or a request link.
pub fn suggestion_for(
    item: &Item,
    matched: Option<&SoarMatch>,
    policy: &Policy,
    soar_present: bool,
) -> String {
    if !soar_present {
        return String::new();
    }
    match matched {
        Some(matched) => {
            let pin = policy.pin(&matched.name);
            match pin {
                Some(version) if matched.versions.iter().any(|v| v == version) => {
                    format!("available: soar install {}@{version}", matched.name)
                }
                Some(version) => format!(
                    "available: soar install {} · pin {version} not in channel (has {}) — request pin: {}",
                    matched.name,
                    matched.versions.join(", "),
                    request_url(item)
                ),
                None => format!("available: soar install {}", matched.name),
            }
        }
        None => format!("no recipe — request it: {}", request_url(item)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_strip_version_and_arch_noise() {
        let c = name_candidates("MissionCenter-1.2.0-x86_64.AppImage");
        assert_eq!(c[0], "missioncenter");
        assert!(c.contains(&"missioncenter".to_string()));

        let c = name_candidates("jsnetmonitor-1.0.7-x86_64.AppImage");
        assert_eq!(c[0], "jsnetmonitor");

        let c = name_candidates("FileZilla3");
        assert!(c.contains(&"filezilla".to_string()));

        let c = name_candidates("tor-browser");
        assert!(c.contains(&"tor-browser".to_string()));
        assert!(c.contains(&"torbrowser".to_string()));

        let c = name_candidates("Flameshot-15.0.0.x86_64.AppImage");
        assert_eq!(c[0], "flameshot");
    }

    #[test]
    fn detects_appimage_magic_bytes() {
        let mut type2 = b"\x7fELF\x02\x01\x01\x00".to_vec();
        type2.extend_from_slice(b"AI\x02");
        assert!(is_appimage_magic(&type2));
        let mut type1 = b"\x7fELF\x02\x01\x01\x00".to_vec();
        type1.extend_from_slice(b"AI\x01");
        assert!(is_appimage_magic(&type1));
        assert!(!is_appimage_magic(b"just text, not an elf"));
        let mut elf_only = b"\x7fELF\x02\x01\x01\x00".to_vec();
        elf_only.extend_from_slice(b"no magic");
        assert!(!is_appimage_magic(&elf_only));
        assert!(!is_appimage_magic(b"\x7fELF"));
    }

    #[test]
    fn percent_encodes_and_builds_issue_urls() {
        assert_eq!(percent_encode("a b/c?d=e"), "a%20b%2Fc%3Fd%3De");
        let url = issue_url("package-request.yml", "package request: Foo", "App: Foo");
        assert!(url.starts_with(
            "https://github.com/delfin-flow/pantry/issues/new?template=package-request.yml&title="
        ));
        assert!(url.contains("package%20request%3A%20Foo"));
    }

    #[test]
    fn suggestion_uses_pin_when_channel_has_it() {
        let item = Item {
            kind: Kind::Executable,
            path: PathBuf::from("/x/foo"),
            label: "foo".to_string(),
            candidates: vec!["foo".to_string()],
        };
        let matched = SoarMatch {
            name: "foo".to_string(),
            repos: vec!["pantry".to_string()],
            versions: vec!["1.0".to_string(), "2.0".to_string()],
        };
        let pin_ok = Policy {
            pins: vec![("foo".to_string(), "2.0".to_string())],
            ..Default::default()
        };
        assert_eq!(
            suggestion_for(&item, Some(&matched), &pin_ok, true),
            "available: soar install foo@2.0"
        );
        let pin_missing = Policy {
            pins: vec![("foo".to_string(), "3.0".to_string())],
            ..Default::default()
        };
        let text = suggestion_for(&item, Some(&matched), &pin_missing, true);
        assert!(text.starts_with("available: soar install foo · pin 3.0 not in channel"));
        assert_eq!(
            suggestion_for(&item, Some(&matched), &Policy::default(), true),
            "available: soar install foo"
        );
        assert!(suggestion_for(&item, None, &Policy::default(), true)
            .starts_with("no recipe — request it: https://github.com/delfin-flow/pantry/issues/new?template=package-request.yml&title="));
        assert_eq!(
            suggestion_for(&item, Some(&matched), &Policy::default(), false),
            ""
        );
    }

    #[test]
    fn desktop_exec_takes_the_first_absolute_path() {
        assert_eq!(
            first_absolute_token("/opt/FileZilla3/bin/filezilla %U").as_deref(),
            Some("/opt/FileZilla3/bin/filezilla")
        );
        assert_eq!(
            first_absolute_token("sh -c '\"$(dirname \"$*\")/x\"' dummy %k"),
            None
        );
        assert_eq!(
            first_absolute_token("\"/home/x/My App/bin/app\" --x").as_deref(),
            Some("/home/x/My App/bin/app")
        );
        let (name, exec) =
            desktop_exec("[Desktop Entry]\nName=My App\nExec=/opt/MyApp/launch %U\n").unwrap();
        assert_eq!(name, "My App");
        assert_eq!(exec.as_deref(), Some("/opt/MyApp/launch"));
        assert!(desktop_exec("[Desktop Entry]\nExec=sh -c true\n").is_none());
    }
}
