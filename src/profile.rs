//! Profiles — shared, versioned app policies (company/team) consumed by pantry.
//!
//! A profile is a TOML file `<id>.toml` found in two places:
//!
//! - `~/.config/pantry/profiles/` — local: hand-placed, config management, a git checkout;
//! - `~/.local/share/soar/packages/*/share/pantry/profiles/` — **installed by a Soar
//!   channel package**: the cheapest signing is the channel's own — Soar verifies the
//!   minisign-signed metadata and the artifact hash when it installs the package, so
//!   pantry needs no crypto and no keys of its own.
//!
//! Format:
//!
//! ```toml
//! version = "3"                       # optional revision label
//! [channels]
//! soar  = ["acme-work"]               # Soar repositories the profile requires (later wins)
//! feeds = ["acme-tools"]              # pantry feed ids the profile requires
//! [pin]
//! missioncenter = "1.2.0"             # desired version of an app, tool or library package
//! [audit]
//! ignore = ["~/.local/bin/pi"]
//! ```
//!
//! Selection: host config `[profile] active = ["base", "acme"]` — later entries win on
//! conflicts; the host config's own `[pin]` / `[audit] ignore` win over every profile.
//!
//! Source precedence ("anything added later wins"): profile channels (later in the list
//! wins) > other configured Soar repositories (later in `soar repo list` wins) > the
//! `pantry` default channel > apt (apt only when Soar has nothing at the desired version).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::config::{entry_matches, parse_string_array, parse_string_value, Config};
use crate::jsonlite::{json_items, json_string_field};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub path: PathBuf,
    /// Found under a Soar package (`share/pantry/profiles/`) rather than the local dir.
    pub installed: bool,
    pub version: Option<String>,
    pub pins: Vec<(String, String)>,
    /// Per-package channel locks: package → Soar repository name (or "apt").
    pub channels: Vec<(String, String)>,
    pub soar_channels: Vec<String>,
    pub feeds: Vec<String>,
    pub ignore: Vec<String>,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

/// `~/.config/pantry/profiles` (or `$XDG_CONFIG_HOME/pantry/profiles`).
pub fn profiles_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir).join("pantry").join("profiles"));
    }
    home().map(|home| home.join(".config").join("pantry").join("profiles"))
}

fn soar_packages_dir() -> Option<PathBuf> {
    home().map(|home| home.join(".local/share/soar/packages"))
}

fn parse_profile(path: &Path, text: &str, installed: bool) -> Result<Profile, String> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();
    let mut profile = Profile {
        id: stem.clone(),
        path: path.to_path_buf(),
        installed,
        version: None,
        pins: Vec::new(),
        channels: Vec::new(),
        soar_channels: Vec::new(),
        feeds: Vec::new(),
        ignore: Vec::new(),
    };
    let mut declared_id: Option<String> = None;
    let mut section = String::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = |err: String| format!("line {}: {err}", index + 1);
        if let Some(rest) = line.strip_prefix('[') {
            let Some(name) = rest.strip_suffix(']') else {
                return Err(at("unterminated section header".to_string()));
            };
            section = name.trim().to_string();
            if !matches!(section.as_str(), "pin" | "channel" | "channels" | "audit") {
                return Err(at(format!("unknown section [{section}]")));
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(at("expected `key = value`".to_string()));
        };
        let key = key.trim();
        let value = value.trim();
        match section.as_str() {
            "" => match key {
                "id" => declared_id = Some(parse_string_value(value).map_err(at)?),
                "version" => profile.version = Some(parse_string_value(value).map_err(at)?),
                other => return Err(at(format!("unknown key `{other}` outside a section"))),
            },
            "pin" => {
                let version = parse_string_value(value).map_err(at)?;
                if key.is_empty() || version.is_empty() {
                    return Err(at("a pin needs a package name and a version".to_string()));
                }
                profile.pins.push((key.to_string(), version));
            }
            "channel" => {
                let channel = parse_string_value(value).map_err(at)?;
                if key.is_empty() || channel.is_empty() {
                    return Err(at(
                        "a channel lock needs a package and a channel".to_string()
                    ));
                }
                profile.channels.push((key.to_string(), channel));
            }
            "channels" => match key {
                "soar" => profile.soar_channels = parse_string_array(value).map_err(at)?,
                "feeds" => profile.feeds = parse_string_array(value).map_err(at)?,
                other => return Err(at(format!("unknown key `{other}` in [channels]"))),
            },
            "audit" => {
                if key != "ignore" {
                    return Err(at(format!("unknown key `{key}` in [audit]")));
                }
                profile.ignore = parse_string_array(value).map_err(at)?;
            }
            _ => return Err(at(format!("key `{key}` outside a section"))),
        }
    }
    if let Some(id) = declared_id {
        if id != stem {
            return Err(format!(
                "profile id `{id}` does not match the filename stem `{stem}`"
            ));
        }
        profile.id = id;
    }
    Ok(profile)
}

fn collect_dir(
    dir: &Path,
    installed: bool,
    out: &mut BTreeMap<String, Profile>,
) -> Result<(), String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("cannot read {}: {err}", dir.display())),
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("toml"))
        .collect();
    paths.sort();
    for path in paths {
        let text = fs::read_to_string(&path)
            .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
        let profile = parse_profile(&path, &text, installed)
            .map_err(|err| format!("{}: {err}", path.display()))?;
        // a local profile shadows an installed one with the same id
        if !installed || !out.contains_key(&profile.id) {
            out.insert(profile.id.clone(), profile);
        }
    }
    Ok(())
}

/// All discovered profiles: local dir first-class, installed channel profile packages
/// shadowed by local files with the same id.
pub fn load_all() -> Result<Vec<Profile>, String> {
    let mut map: BTreeMap<String, Profile> = BTreeMap::new();
    if let Some(packages) = soar_packages_dir() {
        if let Ok(entries) = fs::read_dir(&packages) {
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .collect();
            dirs.sort();
            for dir in dirs {
                collect_dir(&dir.join("share/pantry/profiles"), true, &mut map)?;
            }
        }
    }
    if let Some(dir) = profiles_dir() {
        collect_dir(&dir, false, &mut map)?;
    }
    Ok(map.into_values().collect())
}

pub fn find(id: &str) -> Result<Option<Profile>, String> {
    Ok(load_all()?.into_iter().find(|profile| profile.id == id))
}

/// The merged policy of the host config + its active profiles.
/// A host-config pin that deliberately overrides a profile's pin (local testing wins).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinOverride {
    pub package: String,
    pub profile_id: String,
    pub profile_version: String,
    pub host_version: String,
}

/// A host-config channel lock that overrides a profile's channel lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelOverride {
    pub package: String,
    pub profile_id: String,
    pub profile_channel: String,
    pub host_channel: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Policy {
    pub active: Vec<String>,
    pub missing: Vec<String>,
    pub pins: Vec<(String, String)>,
    pub ignore: Vec<String>,
    pub soar_channels: Vec<String>,
    pub feeds: Vec<String>,
    /// Per-package channel locks merged from profiles + host config (host wins).
    pub channels: Vec<(String, String)>,
    /// Host-config pins that override a profile pin with a different version.
    pub overrides: Vec<PinOverride>,
    /// Host-config channel locks that override a profile's channel lock.
    pub channel_overrides: Vec<ChannelOverride>,
}

/// Merge per-package channel layers (later layers win), then the host config last; host
/// replacements of a profile's channel are recorded for reporting.
pub fn merge_channels(
    layers: &[(&str, &[(String, String)])],
    host_channels: &[(String, String)],
) -> (Vec<(String, String)>, Vec<ChannelOverride>) {
    let mut channels: Vec<(String, String)> = Vec::new();
    let mut origin: Vec<(String, String, String)> = Vec::new();
    for (id, layer) in layers {
        for (pkg, channel) in *layer {
            channels.retain(|(name, _)| name != pkg);
            channels.push((pkg.clone(), channel.clone()));
            origin.retain(|(name, _, _)| name != pkg);
            origin.push((pkg.clone(), channel.clone(), (*id).to_string()));
        }
    }
    let mut overrides = Vec::new();
    for (pkg, host_channel) in host_channels {
        if let Some((_, profile_channel, profile_id)) =
            origin.iter().find(|(name, _, _)| name == pkg)
        {
            if profile_channel != host_channel {
                overrides.push(ChannelOverride {
                    package: pkg.clone(),
                    profile_id: profile_id.clone(),
                    profile_channel: profile_channel.clone(),
                    host_channel: host_channel.clone(),
                });
            }
        }
        channels.retain(|(name, _)| name != pkg);
        channels.push((pkg.clone(), host_channel.clone()));
    }
    (channels, overrides)
}

/// The human-readable lines for host-over-profile channel overrides.
pub fn channel_override_lines(overrides: &[ChannelOverride]) -> Vec<String> {
    overrides
        .iter()
        .map(|o| {
            format!(
                "host config overrides profile '{}' channel {} {} → {}",
                o.profile_id, o.package, o.profile_channel, o.host_channel
            )
        })
        .collect()
}

/// Channel-lock overrides of a single profile against the host config (`profile show`).
pub fn channel_overrides_for(
    profile: &Profile,
    host_channels: &[(String, String)],
) -> Vec<ChannelOverride> {
    merge_channels(&[(&profile.id, &profile.channels)], host_channels).1
}

/// Merge pin layers (earlier layers are overridden by later ones), then apply the host
/// config last. Overrides where the host config replaces a profile pin with a different
/// version are recorded so pantry can tell the user about the overlap.
pub fn merge_pins(
    layers: &[(&str, &[(String, String)])],
    host_pins: &[(String, String)],
) -> (Vec<(String, String)>, Vec<PinOverride>) {
    let mut pins: Vec<(String, String)> = Vec::new();
    let mut origin: Vec<(String, String, String)> = Vec::new(); // (pkg, ver, profile id)
    for (id, layer) in layers {
        for (pkg, version) in *layer {
            pins.retain(|(name, _)| name != pkg);
            pins.push((pkg.clone(), version.clone()));
            origin.retain(|(name, _, _)| name != pkg);
            origin.push((pkg.clone(), version.clone(), (*id).to_string()));
        }
    }
    let mut overrides = Vec::new();
    for (pkg, host_version) in host_pins {
        let profile_origin = origin.iter().find(|(name, _, _)| name == pkg);
        if let Some((_, profile_version, profile_id)) = profile_origin {
            if profile_version != host_version {
                overrides.push(PinOverride {
                    package: pkg.clone(),
                    profile_id: profile_id.clone(),
                    profile_version: profile_version.clone(),
                    host_version: host_version.clone(),
                });
            }
        }
        pins.retain(|(name, _)| name != pkg);
        pins.push((pkg.clone(), host_version.clone()));
    }
    (pins, overrides)
}

/// The human-readable lines for host-over-profile pin overrides.
pub fn override_lines(overrides: &[PinOverride]) -> Vec<String> {
    overrides
        .iter()
        .map(|o| {
            format!(
                "host config overrides profile '{}' pin {} {} → {}",
                o.profile_id, o.package, o.profile_version, o.host_version
            )
        })
        .collect()
}

/// Overrides a single profile's pins against the host config pins (`profile show`).
pub fn overrides_for(profile: &Profile, host_pins: &[(String, String)]) -> Vec<PinOverride> {
    merge_pins(&[(&profile.id, &profile.pins)], host_pins).1
}

pub fn effective(config: &Config) -> Result<Policy, String> {
    let all = load_all()?;
    let mut policy = Policy {
        active: config.active_profiles.clone(),
        ..Default::default()
    };
    let mut layers: Vec<(&str, &[(String, String)])> = Vec::new();
    let mut channel_layers: Vec<(&str, &[(String, String)])> = Vec::new();
    for id in &config.active_profiles {
        match all.iter().find(|profile| &profile.id == id) {
            None => policy.missing.push(id.clone()),
            Some(profile) => {
                layers.push((profile.id.as_str(), profile.pins.as_slice()));
                channel_layers.push((profile.id.as_str(), profile.channels.as_slice()));
                for entry in &profile.ignore {
                    if !policy.ignore.contains(entry) {
                        policy.ignore.push(entry.clone());
                    }
                }
                for channel in &profile.soar_channels {
                    policy.soar_channels.retain(|c| c != channel);
                    policy.soar_channels.push(channel.clone());
                }
                for feed in &profile.feeds {
                    if !policy.feeds.contains(feed) {
                        policy.feeds.push(feed.clone());
                    }
                }
            }
        }
    }
    // the host config is the most local layer: it wins over every profile, and overlaps
    // with different versions are recorded so commands can tell the user
    let (pins, overrides) = merge_pins(&layers, &config.pins);
    policy.pins = pins;
    policy.overrides = overrides;
    let (channels, channel_overrides) = merge_channels(&channel_layers, &config.channels);
    policy.channels = channels;
    policy.channel_overrides = channel_overrides;
    for entry in &config.ignore {
        if !policy.ignore.contains(entry) {
            policy.ignore.push(entry.clone());
        }
    }
    Ok(policy)
}

impl Policy {
    /// The locked channel for `package` (a Soar repository name or "apt"), if any.
    pub fn channel(&self, package: &str) -> Option<&str> {
        self.channels
            .iter()
            .find(|(name, _)| name == package)
            .map(|(_, channel)| channel.as_str())
    }

    pub fn pin(&self, package: &str) -> Option<&str> {
        self.pins
            .iter()
            .find(|(name, _)| name == package)
            .map(|(_, version)| version.as_str())
    }

    pub fn is_ignored(&self, path: &Path, name: &str) -> bool {
        self.ignore
            .iter()
            .any(|entry| entry_matches(entry, path, name))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoarItem {
    pub name: String,
    pub repo: String,
    pub version: String,
}

fn parse_items(text: &str) -> Vec<SoarItem> {
    let Some(blocks) = json_items(text) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for block in blocks {
        let (Some(name), Some(repo), Some(version)) = (
            json_string_field(&block, "name"),
            json_string_field(&block, "repo"),
            json_string_field(&block, "version"),
        ) else {
            continue;
        };
        items.push(SoarItem {
            name,
            repo,
            version,
        });
    }
    items
}

fn run_capture(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn soar_query(package: &str) -> Option<Vec<SoarItem>> {
    let text = run_capture("soar", &["query", package, "-j"])?;
    Some(parse_items(&text))
}

pub fn soar_installed() -> Option<Vec<SoarItem>> {
    let text = run_capture("soar", &["info", "-j"])?;
    Some(parse_items(&text))
}

pub fn soar_repos() -> Option<Vec<String>> {
    let text = run_capture("soar", &["repo", "list", "-j"])?;
    let blocks = json_items(&text)?;
    Some(
        blocks
            .iter()
            .filter_map(|block| json_string_field(block, "name"))
            .collect(),
    )
}

fn dpkg_version(package: &str) -> Option<String> {
    let out = Command::new("dpkg-query")
        .args(["-W", "-f=${Version}", package])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!version.is_empty()).then_some(version)
}

fn apt_has_version(package: &str, version: &str) -> bool {
    let Ok(out) = Command::new("apt-cache").args(["policy", package]).output() else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(candidate) = trimmed.strip_prefix("Candidate:") {
            if candidate.trim() == version {
                return true;
            }
            continue;
        }
        let first = trimmed.trim_start_matches('*').trim_start();
        let token = first.split_whitespace().next().unwrap_or("");
        if token == version {
            return true;
        }
    }
    false
}

/// The precedence key of a repository (smaller = higher priority): profile channels (later
/// in the list wins) > other configured repos (later in `soar repo list` wins) > `pantry`.
pub fn rank_key(repo: &str, profile_channels: &[String], configured: &[String]) -> (u8, i64) {
    if let Some(index) = profile_channels.iter().position(|c| c == repo) {
        return (0, -(index as i64));
    }
    if repo == "pantry" {
        return (2, 0);
    }
    if let Some(index) = configured.iter().position(|c| c == repo) {
        return (1, -(index as i64));
    }
    (3, 0)
}

pub fn best_soar_item<'a>(
    items: &'a [SoarItem],
    package: &str,
    desired: &str,
    policy: &Policy,
    configured: &[String],
) -> Option<&'a SoarItem> {
    let mut candidates: Vec<&SoarItem> = items
        .iter()
        .filter(|item| item.name.eq_ignore_ascii_case(package) && item.version == desired)
        .collect();
    candidates.sort_by_key(|item| rank_key(&item.repo, &policy.soar_channels, configured));
    candidates.into_iter().next()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinAction {
    Ok(&'static str),
    SoarInstall(String),
    AptInstall(String),
    Unavailable(String),
}

/// Another installed copy of the package that the chosen source shadows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shadow {
    pub source: &'static str,
    pub version: String,
}

impl Shadow {
    /// What the owner's own tool would need to remove the shadowing copy — printed only;
    /// pantry never removes packages (decision 0012).
    pub fn removal(&self, package: &str) -> String {
        match self.source {
            "apt" => format!("sudo apt-get remove {package}"),
            _ => format!("soar remove {package}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinStatus {
    pub package: String,
    pub desired: String,
    pub installed: Option<(String, &'static str)>,
    pub action: PinAction,
    /// Other installed copies the profile's version shadows (pantry only informs).
    pub shadowed: Vec<Shadow>,
}

/// What the host currently has for one package (the inputs of `decide`).
#[derive(Debug, Clone, Copy, Default)]
pub struct Facts<'a> {
    pub soar_installed: &'a [String],
    pub apt_installed: Option<&'a str>,
    /// The soar query result; `None` when soar is not available.
    pub soar_items: Option<&'a [SoarItem]>,
    pub apt_has: bool,
}

/// The pure decision for one pin: the profile's version wins; another installed copy is
/// reported as shadowed, never removed by pantry.
pub fn decide(
    package: &str,
    desired: &str,
    facts: Facts<'_>,
    policy: &Policy,
    configured: &[String],
) -> PinStatus {
    let Facts {
        soar_installed,
        apt_installed,
        soar_items,
        apt_has,
    } = facts;
    let soar_version = soar_installed.first().cloned();
    let installed = soar_version
        .clone()
        .map(|version| (version, "soar"))
        .or_else(|| apt_installed.map(|version| (version.to_string(), "apt")));
    let soar_satisfied = soar_installed.iter().any(|v| v == desired);
    let apt_satisfied = apt_installed == Some(desired);
    let locked = policy.channel(package);
    let action = match locked {
        Some("apt") => {
            if apt_satisfied {
                PinAction::Ok("apt")
            } else if apt_has {
                PinAction::AptInstall(format!("sudo apt-get install {}={}", package, desired))
            } else {
                PinAction::Unavailable(format!(
                    "locked to apt, which has no {package} at {desired}"
                ))
            }
        }
        Some(repo) => {
            if soar_satisfied {
                PinAction::Ok("soar")
            } else {
                let items = soar_items.unwrap_or(&[]);
                let in_repo: Vec<&SoarItem> = items
                    .iter()
                    .filter(|item| item.name.eq_ignore_ascii_case(package) && item.repo == repo)
                    .collect();
                if let Some(item) = in_repo.iter().find(|item| item.version == desired) {
                    PinAction::SoarInstall(format!(
                        "soar install {}@{}:{}",
                        package, desired, item.repo
                    ))
                } else if soar_items.is_none() {
                    PinAction::Unavailable(
                        "soar is not on PATH (locked channel not checked)".to_string(),
                    )
                } else {
                    let mut versions: Vec<String> =
                        in_repo.iter().map(|item| item.version.clone()).collect();
                    versions.sort();
                    versions.dedup();
                    if versions.is_empty() {
                        let mut others: Vec<String> = items
                            .iter()
                            .filter(|item| item.name.eq_ignore_ascii_case(package))
                            .map(|item| item.repo.clone())
                            .collect();
                        others.sort();
                        others.dedup();
                        if others.is_empty() {
                            PinAction::Unavailable(format!(
                                "not in locked channel {repo} (nor any other Soar channel)"
                            ))
                        } else {
                            PinAction::Unavailable(format!(
                                "not in locked channel {repo} (present in {})",
                                others.join(", ")
                            ))
                        }
                    } else {
                        PinAction::Unavailable(format!(
                            "version {desired} not in locked channel {repo} (has {})",
                            versions.join(", ")
                        ))
                    }
                }
            }
        }
        None => {
            if soar_satisfied {
                PinAction::Ok("soar")
            } else if apt_satisfied {
                PinAction::Ok("apt")
            } else if let Some(item) = soar_items
                .and_then(|items| best_soar_item(items, package, desired, policy, configured))
            {
                PinAction::SoarInstall(format!(
                    "soar install {}@{}:{}",
                    package, desired, item.repo
                ))
            } else if apt_has {
                PinAction::AptInstall(format!("sudo apt-get install {}={}", package, desired))
            } else {
                let mut versions: Vec<String> = soar_items
                    .unwrap_or(&[])
                    .iter()
                    .filter(|item| item.name.eq_ignore_ascii_case(package))
                    .map(|item| item.version.clone())
                    .collect();
                versions.sort();
                versions.dedup();
                if versions.is_empty() {
                    if soar_items.is_none() {
                        PinAction::Unavailable(
                            "not in apt, and soar is not on PATH (release-asset channels not checked)"
                                .to_string(),
                        )
                    } else {
                        PinAction::Unavailable("not in any Soar channel or apt".to_string())
                    }
                } else {
                    PinAction::Unavailable(format!(
                        "version {desired} not in any channel (has {})",
                        versions.join(", ")
                    ))
                }
            }
        }
    };
    // The chosen source shadows the other one; pantry reports the conflict, the owner's
    // tool removes it.
    let solution_source = match &action {
        PinAction::Ok(source) => Some(*source),
        PinAction::SoarInstall(_) => Some("soar"),
        PinAction::AptInstall(_) => Some("apt"),
        PinAction::Unavailable(_) => None,
    };
    let mut shadowed = Vec::new();
    if solution_source == Some("soar") {
        if let Some(version) = apt_installed {
            shadowed.push(Shadow {
                source: "apt",
                version: version.to_string(),
            });
        }
    } else if solution_source == Some("apt") && !soar_installed.is_empty() {
        shadowed.push(Shadow {
            source: "soar",
            version: soar_installed.join(", "),
        });
    }
    PinStatus {
        package: package.to_string(),
        desired: desired.to_string(),
        installed,
        action,
        shadowed,
    }
}

/// Evaluate pins (desired versions) against installed state and the channels.
pub fn evaluate(pins: &[(String, String)], policy: &Policy) -> Vec<PinStatus> {
    let configured = soar_repos().unwrap_or_default();
    let installed_soar = soar_installed();
    let mut queries: BTreeMap<String, Option<Vec<SoarItem>>> = BTreeMap::new();
    let mut out = Vec::new();
    for (package, desired) in pins {
        let soar_versions: Vec<String> = installed_soar
            .as_ref()
            .map(|items| {
                items
                    .iter()
                    .filter(|item| item.name.eq_ignore_ascii_case(package))
                    .map(|item| item.version.clone())
                    .collect()
            })
            .unwrap_or_default();
        let apt_version = dpkg_version(package);
        let satisfied = soar_versions.iter().any(|v| v == desired)
            || apt_version.as_deref() == Some(desired.as_str());
        let items_opt: Option<Vec<SoarItem>> = if satisfied {
            None
        } else {
            queries
                .entry(package.clone())
                .or_insert_with(|| soar_query(package))
                .clone()
        };
        out.push(decide(
            package,
            desired,
            Facts {
                soar_installed: &soar_versions,
                apt_installed: apt_version.as_deref(),
                soar_items: items_opt.as_deref(),
                apt_has: apt_has_version(package, desired),
            },
            policy,
            &configured,
        ));
    }
    out
}

fn installed_summary(status: &PinStatus) -> String {
    match &status.installed {
        Some((version, via)) => format!("installed {version} ({via})"),
        None => "not installed".to_string(),
    }
}

pub fn plan_line(status: &PinStatus) -> String {
    let base = match &status.action {
        PinAction::Ok(via) => format!(
            "{} {} — ok (installed {}, {via})",
            status.package, status.desired, status.desired
        ),
        PinAction::SoarInstall(spec) => format!(
            "{} {} — {} → {spec}",
            status.package,
            status.desired,
            installed_summary(status)
        ),
        PinAction::AptInstall(command) => format!(
            "{} {} — {} → apt: {command}",
            status.package,
            status.desired,
            installed_summary(status)
        ),
        PinAction::Unavailable(reason) => format!(
            "{} {} — {} — unavailable: {reason}",
            status.package,
            status.desired,
            installed_summary(status)
        ),
    };
    if status.shadowed.is_empty() {
        return base;
    }
    let shadows: Vec<String> = status
        .shadowed
        .iter()
        .map(|shadow| {
            format!(
                "{} {} (remove manually: {})",
                shadow.source,
                shadow.version,
                shadow.removal(&status.package)
            )
        })
        .collect();
    format!("{base} — shadowed: {}", shadows.join("; "))
}

fn channel_checks(profile: &Profile) -> Vec<String> {
    let configured = soar_repos().unwrap_or_default();
    let feed_ids: Vec<String> = crate::feeds::load_definitions()
        .map(|defs| defs.into_iter().map(|d| d.id).collect())
        .unwrap_or_default();
    let mut out = Vec::new();
    for channel in &profile.soar_channels {
        if configured.contains(channel) {
            out.push(format!("  soar {channel} — configured"));
        } else {
            out.push(format!(
                "  soar {channel} — NOT configured in soar (soar repo add …; then soar sync)"
            ));
        }
    }
    for feed in &profile.feeds {
        if feed_ids.contains(feed) {
            out.push(format!("  feeds {feed} — declared"));
        } else {
            out.push(format!(
                "  feeds {feed} — NOT a declared feed (pantry feeds audit for the declared ids)"
            ));
        }
    }
    out
}

/// `pantry profile <list|show|test|apply>`.
pub fn command(args: &[String]) -> ExitCode {
    let Some(action) = args.first().map(String::as_str) else {
        eprintln!("error: missing profile action");
        eprintln!("hint: run 'pantry profile --help'");
        eprintln!("usage: pantry profile <list|show|test|apply>");
        return ExitCode::from(2);
    };
    if crate::help_requested(args) {
        print!("{}", crate::HELP_PROFILE);
        return ExitCode::SUCCESS;
    }
    let rest = &args[1..];
    let config = match crate::config::load() {
        Ok(config) => config,
        Err(err) => {
            eprintln!("error: {err}");
            eprintln!("hint: run 'pantry config test' or 'pantry config fresh'");
            return ExitCode::from(1);
        }
    };
    match action {
        "list" => list(&config),
        "show" => show(rest, &config),
        "test" => test(rest),
        "apply" => apply(rest, &config),
        other => {
            eprintln!("error: unknown profile action '{other}'");
            eprintln!("hint: run 'pantry profile --help'");
            eprintln!("usage: pantry profile <list|show|test|apply>");
            ExitCode::from(2)
        }
    }
}

fn list(config: &Config) -> ExitCode {
    let profiles = match load_all() {
        Ok(profiles) => profiles,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };
    if profiles.is_empty() {
        println!("no profiles found");
        if let Some(dir) = profiles_dir() {
            println!(
                "place <id>.toml in {} (or install a channel package that carries one)",
                dir.display()
            );
        }
        return ExitCode::SUCCESS;
    }
    println!("Profiles ({})", profiles.len());
    for profile in &profiles {
        let active = config
            .active_profiles
            .iter()
            .position(|id| id == &profile.id)
            .map(|index| format!("active #{}", index + 1))
            .unwrap_or_else(|| "—".to_string());
        let mut extras: Vec<String> = Vec::new();
        extras.push(format!("{} pin(s)", profile.pins.len()));
        if !profile.soar_channels.is_empty() {
            extras.push(format!("soar {}", profile.soar_channels.join(", ")));
        }
        if !profile.feeds.is_empty() {
            extras.push(format!("feeds {}", profile.feeds.join(", ")));
        }
        if profile.installed {
            extras.push("installed channel profile".to_string());
        }
        println!(
            "  {:<12} {:<10} {} · {}",
            profile.id,
            active,
            extras.join(" · "),
            profile.path.display()
        );
    }
    ExitCode::SUCCESS
}

fn show(rest: &[String], config: &Config) -> ExitCode {
    let Some(id) = rest
        .iter()
        .find(|a| !a.starts_with('-'))
        .map(|s| s.as_str())
    else {
        eprintln!("error: missing profile id");
        eprintln!("usage: pantry profile show <id>");
        return ExitCode::from(2);
    };
    let profile = match find(id) {
        Ok(Some(profile)) => profile,
        Ok(None) => {
            eprintln!("error: profile '{id}' not found");
            eprintln!("hint: run 'pantry profile list'");
            return ExitCode::from(1);
        }
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };
    let position = config.active_profiles.iter().position(|p| p == &profile.id);
    println!(
        "profile {} ({}) — {}{}",
        profile.id,
        profile.version.as_deref().unwrap_or("no version"),
        profile.path.display(),
        if profile.installed {
            " (installed channel profile)"
        } else {
            ""
        }
    );
    println!(
        "  active: {}",
        position
            .map(|i| format!("yes (#{} of {})", i + 1, config.active_profiles.len()))
            .unwrap_or_else(|| "no".to_string())
    );
    if profile.pins.is_empty() {
        println!("  pins: none");
    } else {
        println!("  pins ({}):", profile.pins.len());
        for (pkg, version) in &profile.pins {
            println!("    {pkg} = {version}");
        }
    }
    if !profile.channels.is_empty() {
        println!("  channel locks ({}):", profile.channels.len());
        for (pkg, channel) in &profile.channels {
            println!("    {pkg} = {channel}");
        }
    }
    let checks = channel_checks(&profile);
    if !checks.is_empty() {
        println!("  channels:");
        for line in checks {
            println!("{line}");
        }
    }
    if !profile.ignore.is_empty() {
        println!("  audit ignore: {}", profile.ignore.join(", "));
    }
    for line in override_lines(&overrides_for(&profile, &config.pins)) {
        println!("  note: {line}");
    }
    for line in channel_override_lines(&channel_overrides_for(&profile, &config.channels)) {
        println!("  note: {line}");
    }
    ExitCode::SUCCESS
}

fn test(rest: &[String]) -> ExitCode {
    let Some(id) = rest
        .iter()
        .find(|a| !a.starts_with('-'))
        .map(|s| s.as_str())
    else {
        eprintln!("error: missing profile id");
        eprintln!("usage: pantry profile test <id>");
        return ExitCode::from(2);
    };
    match find(id) {
        Ok(Some(profile)) => {
            println!(
                "profile ok: {} ({} pin(s), {} soar channel(s), {} feed(s), {} ignore)",
                profile.id,
                profile.pins.len(),
                profile.soar_channels.len(),
                profile.feeds.len(),
                profile.ignore.len()
            );
            ExitCode::SUCCESS
        }
        Ok(None) => {
            eprintln!("error: profile '{id}' not found");
            eprintln!("hint: run 'pantry profile list'");
            ExitCode::from(1)
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(1)
        }
    }
}

fn apply(rest: &[String], config: &Config) -> ExitCode {
    let dry_run = rest.iter().any(|a| a == "--dry-run");
    let Some(id) = rest
        .iter()
        .find(|a| !a.starts_with('-'))
        .map(|s| s.as_str())
    else {
        eprintln!("error: missing profile id");
        eprintln!("usage: pantry profile apply <id> [--dry-run]");
        return ExitCode::from(2);
    };
    let profile = match find(id) {
        Ok(Some(profile)) => profile,
        Ok(None) => {
            eprintln!("error: profile '{id}' not found");
            eprintln!("hint: run 'pantry profile list'");
            return ExitCode::from(1);
        }
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };
    let say = |text: String| {
        if dry_run {
            println!("{text}");
        } else {
            eprintln!("{text}");
        }
    };
    say(format!(
        "pantry profile apply {}{}",
        profile.id,
        if dry_run { " (dry-run)" } else { "" }
    ));
    say(String::new());
    let checks = channel_checks(&profile);
    if !checks.is_empty() {
        say("channels".to_string());
        for line in &checks {
            say(line.clone());
        }
        say(String::new());
    }
    // The named profile's pins and channel locks, with the host config overriding (last).
    let (pins, overrides) = merge_pins(&[(&profile.id, &profile.pins)], &config.pins);
    let (channels, channel_overrides) =
        merge_channels(&[(&profile.id, &profile.channels)], &config.channels);
    let policy = Policy {
        active: vec![profile.id.clone()],
        missing: Vec::new(),
        pins: pins.clone(),
        ignore: profile.ignore.clone(),
        soar_channels: profile.soar_channels.clone(),
        feeds: profile.feeds.clone(),
        channels,
        overrides: Vec::new(),
        channel_overrides: Vec::new(),
    };
    let statuses = evaluate(&pins, &policy);
    say("plan".to_string());
    let mut ok = 0usize;
    let mut manual = 0usize;
    let mut missing = 0usize;
    let mut failed = 0usize;
    let shadowed: usize = statuses.iter().map(|status| status.shadowed.len()).sum();
    for status in &statuses {
        match &status.action {
            PinAction::Ok(_) => {
                ok += 1;
                say(format!("  {}", plan_line(status)));
            }
            PinAction::SoarInstall(spec) => {
                if dry_run {
                    say(format!("  {}", plan_line(status)));
                } else {
                    say(format!("  {}", plan_line(status)));
                    say(format!("  running: {spec}"));
                    let spec_arg = spec.strip_prefix("soar install ").unwrap_or(spec);
                    let outcome = Command::new("soar")
                        .args(["install", "-y", spec_arg])
                        .status();
                    match outcome {
                        Ok(s) if s.success() => ok += 1,
                        Ok(s) => {
                            failed += 1;
                            say(format!("  result: FAILED ({s})"));
                        }
                        Err(err) => {
                            failed += 1;
                            say(format!("  result: FAILED ({err})"));
                        }
                    }
                }
            }
            PinAction::AptInstall(_) => {
                manual += 1;
                say(format!("  {}", plan_line(status)));
            }
            PinAction::Unavailable(_) => {
                missing += 1;
                say(format!("  {}", plan_line(status)));
            }
        }
    }
    for line in override_lines(&overrides) {
        say(format!("  note: {line}"));
    }
    for line in channel_override_lines(&channel_overrides) {
        say(format!("  note: {line}"));
    }
    say(String::new());
    say("Summary".to_string());
    if shadowed > 0 {
        say(format!(
            "  ok: {ok} · manual (apt): {manual} · unavailable: {missing} · failed: {failed} · shadowed: {shadowed}"
        ));
    } else {
        say(format!(
            "  ok: {ok} · manual (apt): {manual} · unavailable: {missing} · failed: {failed}"
        ));
    }
    say(format!(
        "  result: {}",
        if failed > 0 {
            "FAILED (a delegate failed)"
        } else if dry_run {
            "dry-run (nothing run)"
        } else if missing > 0 || manual > 0 {
            "partial (manual / unavailable entries remain)"
        } else {
            "ok"
        }
    ));
    if failed > 0 || (!dry_run && (missing > 0 || manual > 0)) {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"
version = "3"

[channels]
soar = ["acme-work", "acme-core"]
feeds = ["acme-tools"]

[pin]
missioncenter = "1.2.0"
filezilla = "20261220-013431"

[audit]
ignore = ["~/.local/bin/pi"]
"#;

    #[test]
    fn parses_a_profile() {
        let profile = parse_profile(Path::new("/x/acme.toml"), FIXTURE, false).unwrap();
        assert_eq!(profile.id, "acme");
        assert_eq!(profile.version.as_deref(), Some("3"));
        assert_eq!(profile.pins.len(), 2);
        assert_eq!(
            profile.soar_channels,
            vec!["acme-work".to_string(), "acme-core".to_string()]
        );
        assert_eq!(profile.feeds, vec!["acme-tools".to_string()]);
        assert_eq!(profile.ignore, vec!["~/.local/bin/pi".to_string()]);
    }

    #[test]
    fn rejects_mismatched_id_and_unknown_keys() {
        let text = "id = \"other\"\n[pin]\nfoo = \"1.0\"\n";
        assert!(parse_profile(Path::new("/x/acme.toml"), text, false).is_err());
        let text = "[channel]\nsoar = []\n";
        assert!(parse_profile(Path::new("/x/acme.toml"), text, false).is_err());
        let text = "[pin]\nfoo = 1\n";
        assert!(parse_profile(Path::new("/x/acme.toml"), text, false).is_err());
    }

    fn facts<'a>(
        soar_installed: &'a [String],
        apt_installed: Option<&'a str>,
        soar_items: Option<&'a [SoarItem]>,
        apt_has: bool,
    ) -> Facts<'a> {
        Facts {
            soar_installed,
            apt_installed,
            soar_items,
            apt_has,
        }
    }

    #[test]
    fn channel_lock_restricts_the_repo_and_blocks_fallback() {
        let policy = Policy {
            channels: vec![("foo".to_string(), "acme-core".to_string())],
            ..Default::default()
        };
        let configured = vec!["soarpkgs".to_string(), "pantry".to_string()];
        let items = vec![
            SoarItem {
                name: "foo".into(),
                repo: "soarpkgs".into(),
                version: "2.0".into(),
            },
            SoarItem {
                name: "foo".into(),
                repo: "acme-core".into(),
                version: "1.0".into(),
            },
        ];
        // desired 1.0 exists only in the locked repo → chosen there even though a newer
        // version exists elsewhere
        let status = decide(
            "foo",
            "1.0",
            facts(&[], None, Some(&items), false),
            &policy,
            &configured,
        );
        assert_eq!(
            status.action,
            PinAction::SoarInstall("soar install foo@1.0:acme-core".into())
        );
        // desired 2.0 exists only outside the locked repo → unavailable, no fallback
        let status = decide(
            "foo",
            "2.0",
            facts(&[], None, Some(&items), false),
            &policy,
            &configured,
        );
        assert!(matches!(
            &status.action,
            PinAction::Unavailable(reason) if reason.contains("not in locked channel acme-core (has 1.0)")
        ));
        // apt has no say once a soar channel is locked
        let status = decide(
            "foo",
            "2.0",
            facts(&[], None, Some(&items), true),
            &policy,
            &configured,
        );
        assert!(matches!(status.action, PinAction::Unavailable(_)));

        // lock to apt: uses apt only and ignores the Soar channels
        let apt_policy = Policy {
            channels: vec![("foo".to_string(), "apt".to_string())],
            ..Default::default()
        };
        let status = decide(
            "foo",
            "2.0",
            facts(&[], None, Some(&items), true),
            &apt_policy,
            &configured,
        );
        assert_eq!(
            status.action,
            PinAction::AptInstall("sudo apt-get install foo=2.0".into())
        );
        let status = decide(
            "foo",
            "2.0",
            facts(&[], Some("2.0"), Some(&items), false),
            &apt_policy,
            &configured,
        );
        assert_eq!(status.action, PinAction::Ok("apt"));
        let status = decide(
            "foo",
            "3.0",
            facts(&[], None, Some(&items), false),
            &apt_policy,
            &configured,
        );
        assert!(matches!(
            &status.action,
            PinAction::Unavailable(reason) if reason.contains("locked to apt")
        ));
    }

    #[test]
    fn merge_channels_later_layers_then_host_win_with_override_notes() {
        let base = vec![("filezilla".to_string(), "acme-core".to_string())];
        let acme = vec![("filezilla".to_string(), "acme-work".to_string())];
        let (channels, overrides) = merge_channels(&[("base", &base), ("acme", &acme)], &[]);
        assert_eq!(
            channels,
            vec![("filezilla".to_string(), "acme-work".to_string())]
        );
        assert!(overrides.is_empty());
        let host = vec![("filezilla".to_string(), "pantry".to_string())];
        let (channels, overrides) = merge_channels(&[("base", &base), ("acme", &acme)], &host);
        assert_eq!(channels, host);
        assert_eq!(overrides.len(), 1);
        assert!(channel_override_lines(&overrides)[0]
            .contains("host config overrides profile 'acme' channel filezilla acme-work → pantry"));
        let same = vec![("filezilla".to_string(), "acme-work".to_string())];
        assert!(merge_channels(&[("base", &base), ("acme", &acme)], &same)
            .1
            .is_empty());
    }

    #[test]
    fn parses_per_package_channel_locks() {
        let profile = parse_profile(
            Path::new("/x/acme.toml"),
            "[channel]\nfilezilla = \"acme-work\"\nfoo = \"apt\"\n",
            false,
        )
        .unwrap();
        assert_eq!(
            profile.channels,
            vec![
                ("filezilla".to_string(), "acme-work".to_string()),
                ("foo".to_string(), "apt".to_string())
            ]
        );
    }

    #[test]
    fn decide_prefers_the_profile_version_and_reports_shadows() {
        let policy = Policy {
            soar_channels: vec!["acme-core".to_string()],
            ..Default::default()
        };
        let configured = vec!["soarpkgs".to_string(), "pantry".to_string()];
        let items = vec![
            SoarItem {
                name: "foo".into(),
                repo: "pantry".into(),
                version: "2.0".into(),
            },
            SoarItem {
                name: "foo".into(),
                repo: "acme-core".into(),
                version: "2.0".into(),
            },
        ];
        // apt has 1.0; the profile wants 2.0 → Soar install through the profile channel,
        // and the apt copy is reported as shadowed (pantry never removes it).
        let status = decide(
            "foo",
            "2.0",
            facts(&[], Some("1.0"), Some(&items), false),
            &policy,
            &configured,
        );
        assert_eq!(
            status.action,
            PinAction::SoarInstall("soar install foo@2.0:acme-core".into())
        );
        assert_eq!(
            status.shadowed,
            vec![Shadow {
                source: "apt",
                version: "1.0".into()
            }]
        );
        assert!(plan_line(&status)
            .contains("shadowed: apt 1.0 (remove manually: sudo apt-get remove foo)"));

        // Already at the profile's version via Soar: ok, the apt copy still shadowed.
        let status = decide(
            "foo",
            "2.0",
            facts(&["2.0".into()], Some("1.0"), Some(&items), false),
            &policy,
            &configured,
        );
        assert_eq!(status.action, PinAction::Ok("soar"));
        assert_eq!(status.shadowed.len(), 1);

        // Only apt has the profile's version: apt is the action, the Soar copy is shadowed.
        let status = decide(
            "foo",
            "3.0",
            facts(&["2.0".into()], None, Some(&items), true),
            &policy,
            &configured,
        );
        assert_eq!(
            status.action,
            PinAction::AptInstall("sudo apt-get install foo=3.0".into())
        );
        assert_eq!(
            status.shadowed,
            vec![Shadow {
                source: "soar",
                version: "2.0".into()
            }]
        );

        // Already at the profile's version via apt, with a Soar copy shadowed.
        let status = decide(
            "foo",
            "3.0",
            facts(&["2.0".into()], Some("3.0"), Some(&items), true),
            &policy,
            &configured,
        );
        assert_eq!(status.action, PinAction::Ok("apt"));
        assert_eq!(status.shadowed.len(), 1);

        // No channel has the version: unavailable and it says what versions exist.
        let status = decide(
            "foo",
            "9.0",
            facts(&[], None, Some(&items), false),
            &policy,
            &configured,
        );
        assert!(matches!(
            &status.action,
            PinAction::Unavailable(reason) if reason.contains("version 9.0 not in any channel (has 2.0)")
        ));
        assert!(status.shadowed.is_empty());

        // Soar unavailable and apt lacks it: the unavailable reason says so.
        let status = decide(
            "foo",
            "9.0",
            facts(&[], None, None, false),
            &policy,
            &configured,
        );
        assert!(matches!(
            &status.action,
            PinAction::Unavailable(reason) if reason.contains("soar is not on PATH")
        ));
    }

    #[test]
    fn merge_pins_later_layers_then_host_win_and_overrides_are_reported() {
        let base = vec![
            ("filezilla".to_string(), "1.0".to_string()),
            ("foo".to_string(), "1.0".to_string()),
        ];
        let acme = vec![("filezilla".to_string(), "2.0".to_string())];
        let (pins, overrides) = merge_pins(&[("base", &base), ("acme", &acme)], &[]);
        assert_eq!(
            pins,
            vec![
                ("foo".to_string(), "1.0".to_string()),
                ("filezilla".to_string(), "2.0".to_string())
            ]
        );
        assert!(overrides.is_empty());

        // host config replaces the profile pin with another version -> recorded
        let host = vec![("filezilla".to_string(), "9.9".to_string())];
        let (pins, overrides) = merge_pins(&[("base", &base), ("acme", &acme)], &host);
        assert!(pins.contains(&("filezilla".to_string(), "9.9".to_string())));
        assert_eq!(overrides.len(), 1);
        assert_eq!(overrides[0].profile_id, "acme");
        assert_eq!(overrides[0].profile_version, "2.0");
        assert_eq!(overrides[0].host_version, "9.9");
        assert!(override_lines(&overrides)[0]
            .contains("host config overrides profile 'acme' pin filezilla 2.0 → 9.9"));

        // the same version is not an overlap worth reporting
        let host = vec![("filezilla".to_string(), "2.0".to_string())];
        let (_pins, overrides) = merge_pins(&[("base", &base), ("acme", &acme)], &host);
        assert!(overrides.is_empty());
    }

    #[test]
    fn precedence_ranks_profile_channels_then_other_repos_then_pantry() {
        let profile_channels = vec!["acme-work".to_string(), "acme-core".to_string()];
        let configured = vec!["soarpkgs".to_string(), "pantry".to_string()];
        let mut repos = vec!["pantry", "soarpkgs", "acme-core", "acme-work"];
        repos.sort_by_key(|r| rank_key(r, &profile_channels, &configured));
        // later in the profile channel list wins → acme-core before acme-work
        assert_eq!(repos, vec!["acme-core", "acme-work", "soarpkgs", "pantry"]);
    }

    #[test]
    fn best_item_picks_the_highest_precedence_repo_at_the_desired_version() {
        let policy = Policy {
            soar_channels: vec!["acme-core".to_string()],
            ..Default::default()
        };
        let configured = vec!["soarpkgs".to_string(), "pantry".to_string()];
        let items = vec![
            SoarItem {
                name: "foo".into(),
                repo: "pantry".into(),
                version: "1.0".into(),
            },
            SoarItem {
                name: "foo".into(),
                repo: "soarpkgs".into(),
                version: "1.0".into(),
            },
            SoarItem {
                name: "foo".into(),
                repo: "acme-core".into(),
                version: "1.0".into(),
            },
            SoarItem {
                name: "foo".into(),
                repo: "acme-core".into(),
                version: "2.0".into(),
            },
        ];
        let chosen = best_soar_item(&items, "foo", "1.0", &policy, &configured).unwrap();
        assert_eq!(chosen.repo, "acme-core");
        assert_eq!(chosen.version, "1.0");
        assert!(best_soar_item(&items, "foo", "3.0", &policy, &configured).is_none());
    }
}
