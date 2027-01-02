//! Pure feed model: `feeds/<id>.toml` definitions, deb822 / one-line apt source
//! parsing, the scoped managed paths and the shared source classification.
//!
//! Parsing uses the shared bounded TOML parser (`domain::toml`); validation is
//! fail-closed (decision 0003/0021). No I/O here — file discovery and writing live
//! in the feeds component.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::domain::pgp;
use crate::domain::toml::{self, Value};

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
        let doc = toml::parse(text)?;
        let mut table: BTreeMap<String, Value> = BTreeMap::new();
        for entry in doc.entries() {
            if !entry.section.is_empty() {
                return Err("table headers are not supported in feed definitions".into());
            }
            if !matches!(
                entry.key.as_str(),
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
                return Err(format!("unknown field '{}'", entry.key));
            }
            table.insert(entry.key.clone(), entry.value.clone());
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
// Managed paths and rendering (write path contracts)
// ---------------------------------------------------------------------------

pub fn valid_feed_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn managed_sources_path(sources_dir: &Path, id: &str) -> PathBuf {
    sources_dir.join(format!("pantry-{id}.sources"))
}

pub fn managed_key_path(keyring_dir: &Path, id: &str) -> PathBuf {
    keyring_dir.join(format!("pantry-{id}.asc"))
}

pub fn managed_paths(sources_dir: &Path, keyring_dir: &Path, id: &str) -> [PathBuf; 2] {
    [
        managed_sources_path(sources_dir, id),
        managed_key_path(keyring_dir, id),
    ]
}

/// Render the deb822 source file for a feed. `Signed-By` always points at the
/// pantry-scoped key file written alongside it, never a global keyring.
pub fn render_sources(feed: &FeedDef, key_path: &Path) -> String {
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

pub fn key_file_content(key: &str) -> String {
    if key.ends_with('\n') {
        key.to_string()
    } else {
        format!("{key}\n")
    }
}

// ---------------------------------------------------------------------------
// Apt sources parsing (read-only)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceStanza {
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

pub fn parse_deb822(content: &str, file: &str) -> Vec<SourceStanza> {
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

pub fn parse_one_line(content: &str, file: &str) -> Vec<SourceStanza> {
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

// ---------------------------------------------------------------------------
// Source classification (one home — AR-37)
// ---------------------------------------------------------------------------

pub fn normalize_uri(uri: &str) -> String {
    uri.trim().trim_end_matches('/').to_ascii_lowercase()
}

pub fn declared_uris(feeds: &[FeedDef]) -> Vec<String> {
    feeds.iter().map(|feed| normalize_uri(&feed.uri)).collect()
}

/// One apt source file (or `sources.list`) with its stanzas classified against the
/// declared feed registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFileView {
    pub file: String,
    pub basename: String,
    /// Unique URIs of the file's stanzas, in encounter order.
    pub uris: Vec<String>,
    /// Whether at least one stanza URI matches a declared feed.
    pub covered: bool,
}

pub fn basename(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
        .to_string()
}

pub fn join_unique(items: &[String]) -> String {
    let mut out: Vec<&str> = Vec::new();
    for item in items {
        if !out.contains(&item.as_str()) {
            out.push(item.as_str());
        }
    }
    out.join(", ")
}

/// Group all stanzas by file (sorted by path) and classify each file as covered by a
/// declared feed or unmanaged. Consumed by the audit report, the self-health warnings
/// and `pantry audit`'s unmanaged-source list.
pub fn classify_sources(feeds: &[FeedDef], stanzas: &[SourceStanza]) -> Vec<SourceFileView> {
    let declared = declared_uris(feeds);
    let mut by_file: BTreeMap<String, Vec<&SourceStanza>> = BTreeMap::new();
    for stanza in stanzas {
        by_file.entry(stanza.file.clone()).or_default().push(stanza);
    }
    by_file
        .into_iter()
        .map(|(file, file_stanzas)| {
            let covered = file_stanzas.iter().any(|stanza| {
                stanza
                    .uris
                    .iter()
                    .any(|uri| declared.iter().any(|d| d == &normalize_uri(uri)))
            });
            let mut uris: Vec<String> = Vec::new();
            for stanza in &file_stanzas {
                for uri in &stanza.uris {
                    uris.push(uri.clone());
                }
            }
            SourceFileView {
                basename: basename(&file),
                file,
                uris,
                covered,
            }
        })
        .collect()
}

/// The unmanaged source files (no stanza URI matches a declared feed), in file order.
pub fn unmanaged_files(feeds: &[FeedDef], stanzas: &[SourceStanza]) -> Vec<SourceFileView> {
    classify_sources(feeds, stanzas)
        .into_iter()
        .filter(|view| !view.covered)
        .collect()
}

/// The stanzas whose URI matches `feed`'s URI.
pub fn stanzas_for_feed<'a>(feed: &FeedDef, stanzas: &'a [SourceStanza]) -> Vec<&'a SourceStanza> {
    let feed_uri = normalize_uri(&feed.uri);
    stanzas
        .iter()
        .filter(|stanza| stanza.uris.iter().any(|uri| normalize_uri(uri) == feed_uri))
        .collect()
}

/// Basenames of the unmanaged source files.
pub fn unmanaged_source_basenames(feeds: &[FeedDef], stanzas: &[SourceStanza]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for view in unmanaged_files(feeds, stanzas) {
        if !names.contains(&view.basename) {
            names.push(view.basename);
        }
    }
    names
}

// ---------------------------------------------------------------------------
// Embedded definitions (static data)
// ---------------------------------------------------------------------------

pub fn embedded_feeds() -> Result<Vec<FeedDef>, String> {
    let mut defs = Vec::new();
    for (name, text) in [
        ("charm", include_str!("../../feeds/charm.toml")),
        (
            "claude-desktop",
            include_str!("../../feeds/claude-desktop.toml"),
        ),
        ("cloudflared", include_str!("../../feeds/cloudflared.toml")),
        ("codelite", include_str!("../../feeds/codelite.toml")),
        ("dbeaver", include_str!("../../feeds/dbeaver.toml")),
        ("docker", include_str!("../../feeds/docker.toml")),
        (
            "google-chrome",
            include_str!("../../feeds/google-chrome.toml"),
        ),
        (
            "microsoft-edge",
            include_str!("../../feeds/microsoft-edge.toml"),
        ),
        (
            "sublime-text",
            include_str!("../../feeds/sublime-text.toml"),
        ),
        ("vscode", include_str!("../../feeds/vscode.toml")),
    ] {
        defs.push(
            FeedDef::parse(text).map_err(|err| format!("embedded feeds/{name}.toml: {err}"))?,
        );
    }
    defs.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(defs)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYNTHETIC_KEY: &str = "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\nxgYEAAAAAAE=\n-----END PGP PUBLIC KEY BLOCK-----\n";
    const SYNTHETIC_FP: &str = "BCC1653DA4E4393ADE89C8208E6D399CC45DFE81";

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
        let edge = FeedDef::parse(include_str!("../../feeds/microsoft-edge.toml")).unwrap();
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
        // table headers are not part of the feed schema
        assert!(FeedDef::parse(&format!("[feed]\n{}", feed_fixture("demo", ""))).is_err());
    }

    #[test]
    fn parses_committed_feeds_and_matches_keys() {
        let edge = FeedDef::parse(include_str!("../../feeds/microsoft-edge.toml")).unwrap();
        assert_eq!(edge.id, "microsoft-edge");
        assert_eq!(edge.archs, vec!["amd64"]);
        assert_eq!(
            edge.fingerprints,
            vec!["BC528686B50D79E339D3721CEB3E94ADBE1229CF"]
        );
        assert!(!edge.paid);

        let docker = FeedDef::parse(include_str!("../../feeds/docker.toml")).unwrap();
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
                "google-chrome" => include_str!("../../feeds/google-chrome.toml"),
                "sublime-text" => include_str!("../../feeds/sublime-text.toml"),
                "vscode" => include_str!("../../feeds/vscode.toml"),
                "dbeaver" => include_str!("../../feeds/dbeaver.toml"),
                "claude-desktop" => include_str!("../../feeds/claude-desktop.toml"),
                "cloudflared" => include_str!("../../feeds/cloudflared.toml"),
                "charm" => include_str!("../../feeds/charm.toml"),
                "codelite" => include_str!("../../feeds/codelite.toml"),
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
        let mut expected: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("toml"))
            .map(|path| path.file_stem().unwrap().to_string_lossy().into_owned())
            .collect();
        expected.sort();
        let defs = embedded_feeds().unwrap();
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
    fn classifies_covered_and_unmanaged_source_files() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let stanzas = vec![
            SourceStanza {
                file: "/etc/apt/sources.list.d/pantry-demo.sources".into(),
                uris: vec!["https://example.test/repo".into()],
                enabled: true,
                signed_by: vec![],
            },
            SourceStanza {
                file: "/etc/apt/sources.list.d/other.sources".into(),
                uris: vec!["https://other.test/repo".into()],
                enabled: true,
                signed_by: vec![],
            },
        ];
        let views = classify_sources(std::slice::from_ref(&feed), &stanzas);
        assert_eq!(views.len(), 2);
        assert!(
            views
                .iter()
                .find(|v| v.file.ends_with("pantry-demo.sources"))
                .unwrap()
                .covered
        );
        assert!(
            !views
                .iter()
                .find(|v| v.file.ends_with("other.sources"))
                .unwrap()
                .covered
        );
        assert_eq!(
            unmanaged_source_basenames(&[feed], &stanzas),
            vec!["other.sources".to_string()]
        );
    }

    #[test]
    fn renders_flat_repo_without_components_or_archs() {
        let sublime = FeedDef::parse(include_str!("../../feeds/sublime-text.toml")).unwrap();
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
}
