//! Pure profile model and policy logic (company/team app policies).
//!
//! A profile is a TOML file `<id>.toml` (see `pantry profile --help`):
//!
//! ```toml
//! version = "3"                       # optional revision label
//! [channels]
//! soar  = ["acme-work"]               # Soar repositories the profile requires (later wins)
//! feeds = ["acme-tools"]              # pantry feed ids the profile requires
//! [pin]
//! missioncenter = "1.2.0"             # desired version of an app, tool or library package
//! [channel]
//! filezilla = "acme-work"             # per-package channel lock (a Soar repo or "apt")
//! [audit]
//! ignore = ["~/.local/bin/pi"]
//! ```
//!
//! Selection: host config `[profile] active = ["base", "acme"]` — later entries win on
//! conflicts; the host config's own `[pin]` / `[channel]` / `[audit] ignore` win over
//! every profile.
//!
//! Source precedence ("anything added later wins"): profile channels (later in the list
//! wins) > other configured Soar repositories (later in `soar repo list` wins) > the
//! `pantry` default channel > apt (apt only when Soar has nothing at the desired version).
//!
//! This module is pure: discovery, probing and printing live in the profile component.

use std::path::{Path, PathBuf};

use crate::domain::config::{entry_matches, Config};
use crate::domain::toml::{self, Value};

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

fn string_value(value: &Value) -> Result<String, String> {
    match value {
        Value::Str(text) => Ok(text.clone()),
        other => Err(format!(
            "expected a quoted string, found `{}`",
            describe(other)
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

pub fn parse_profile(path: &Path, text: &str, installed: bool) -> Result<Profile, String> {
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
    let doc = toml::parse(text)?;
    for (section, line) in doc.sections() {
        if !matches!(section.as_str(), "pin" | "channel" | "channels" | "audit") {
            return Err(format!("line {line}: unknown section [{section}]"));
        }
    }
    for entry in doc.entries() {
        let at = |err: String| format!("line {}: {err}", entry.line);
        match entry.section.as_str() {
            "" => match entry.key.as_str() {
                "id" => declared_id = Some(string_value(&entry.value).map_err(at)?),
                "version" => profile.version = Some(string_value(&entry.value).map_err(at)?),
                other => return Err(at(format!("unknown key `{other}` outside a section"))),
            },
            "pin" => {
                let version = string_value(&entry.value).map_err(at)?;
                if entry.key.is_empty() || version.is_empty() {
                    return Err(at("a pin needs a package name and a version".to_string()));
                }
                profile.pins.push((entry.key.clone(), version));
            }
            "channel" => {
                let channel = string_value(&entry.value).map_err(at)?;
                if entry.key.is_empty() || channel.is_empty() {
                    return Err(at(
                        "a channel lock needs a package and a channel".to_string()
                    ));
                }
                profile.channels.push((entry.key.clone(), channel));
            }
            "channels" => match entry.key.as_str() {
                "soar" => profile.soar_channels = string_array(&entry.value).map_err(at)?,
                "feeds" => profile.feeds = string_array(&entry.value).map_err(at)?,
                other => return Err(at(format!("unknown key `{other}` in [channels]"))),
            },
            "audit" => {
                if entry.key != "ignore" {
                    return Err(at(format!("unknown key `{}` in [audit]", entry.key)));
                }
                profile.ignore = string_array(&entry.value).map_err(at)?;
            }
            other => return Err(at(format!("unknown section [{other}]"))),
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

/// The merged policy of the host config + its active profiles (pure: profiles are
/// already discovered by the caller).
pub fn effective_policy(config: &Config, profiles: &[Profile]) -> Policy {
    let mut policy = Policy {
        active: config.active_profiles.clone(),
        ..Default::default()
    };
    let mut layers: Vec<(&str, &[(String, String)])> = Vec::new();
    let mut channel_layers: Vec<(&str, &[(String, String)])> = Vec::new();
    for id in &config.active_profiles {
        match profiles.iter().find(|profile| &profile.id == id) {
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
    // with a different version are recorded so commands can tell the user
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
    policy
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

    pub fn is_ignored(&self, path: &Path, name: &str, home: Option<&Path>) -> bool {
        self.ignore
            .iter()
            .any(|entry| entry_matches(entry, path, name, home))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoarItem {
    pub name: String,
    pub repo: String,
    pub version: String,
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

/// The highest-precedence item at the desired version. The tie-breaker is total
/// (rank key, then repo name, then version) so equal-rank repos never depend on tool order.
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
    candidates.sort_by(|a, b| {
        rank_key(&a.repo, &policy.soar_channels, configured)
            .cmp(&rank_key(&b.repo, &policy.soar_channels, configured))
            .then_with(|| a.repo.cmp(&b.repo))
            .then_with(|| a.version.cmp(&b.version))
    });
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
    /// The Soar repository of the copy, when the shadow is a Soar install.
    pub repo: Option<String>,
    pub version: String,
}

impl Shadow {
    /// What the owner's own tool would need to remove the shadowing copy — printed only;
    /// pantry never removes packages (decision 0012/0018).
    pub fn removal(&self, package: &str) -> String {
        match self.source {
            "apt" => format!("sudo apt-get remove {package}"),
            _ => format!("soar remove {package}"),
        }
    }

    fn label(&self) -> String {
        match &self.repo {
            Some(repo) => format!("{} {} ({})", self.source, self.version, repo),
            None => format!("{} {}", self.source, self.version),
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
    /// Installed Soar copies of the package (with their repository).
    pub soar_installed: &'a [SoarItem],
    pub apt_installed: Option<&'a str>,
    /// The soar query result; `None` when soar is not available.
    pub soar_items: Option<&'a [SoarItem]>,
    pub apt_has: bool,
}

/// The pure decision for one pin: the profile's version wins; a locked channel is an
/// assertion about the installed copy (decision 0018 — an installed copy from another
/// repository does not satisfy the lock and is reported as shadowed); another installed
/// copy is reported as shadowed, never removed by pantry.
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
    let mut installed_sorted: Vec<&SoarItem> = soar_installed
        .iter()
        .filter(|item| item.name.eq_ignore_ascii_case(package))
        .collect();
    installed_sorted.sort_by(|a, b| a.repo.cmp(&b.repo).then_with(|| a.version.cmp(&b.version)));
    let installed = installed_sorted
        .first()
        .map(|item| (item.version.clone(), "soar"))
        .or_else(|| apt_installed.map(|version| (version.to_string(), "apt")));

    let locked = policy.channel(package);
    let locked_repo = match locked {
        Some("apt") => None,
        Some(repo) => Some(repo),
        None => None,
    };

    let soar_satisfied = match locked_repo {
        Some(repo) => installed_sorted
            .iter()
            .any(|item| item.version == desired && item.repo == repo),
        None => {
            locked != Some("apt") && installed_sorted.iter().any(|item| item.version == desired)
        }
    };
    let apt_satisfied = apt_installed == Some(desired);

    let mut chosen_repo: Option<String> = None;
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
                chosen_repo = Some(repo.to_string());
                PinAction::Ok("soar")
            } else {
                let items = soar_items.unwrap_or(&[]);
                let in_repo: Vec<&SoarItem> = items
                    .iter()
                    .filter(|item| item.name.eq_ignore_ascii_case(package) && item.repo == repo)
                    .collect();
                if let Some(item) = in_repo.iter().find(|item| item.version == desired) {
                    chosen_repo = Some(item.repo.clone());
                    PinAction::SoarInstall(format!(
                        "soar install {}@{}:{}",
                        package, desired, item.repo
                    ))
                } else if soar_items.is_none() {
                    PinAction::Unavailable(
                        "soar unavailable (locked channel not checked)".to_string(),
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
                // deterministic pick of the installed copy that satisfies the pin
                let winner = installed_sorted
                    .iter()
                    .filter(|item| item.version == desired)
                    .min_by(|a, b| {
                        rank_key(&a.repo, &policy.soar_channels, configured)
                            .cmp(&rank_key(&b.repo, &policy.soar_channels, configured))
                            .then_with(|| a.repo.cmp(&b.repo))
                    });
                if let Some(item) = winner {
                    chosen_repo = Some(item.repo.clone());
                }
                PinAction::Ok("soar")
            } else if apt_satisfied {
                PinAction::Ok("apt")
            } else if let Some(item) = soar_items
                .and_then(|items| best_soar_item(items, package, desired, policy, configured))
            {
                chosen_repo = Some(item.repo.clone());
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
                            "not in apt, and soar unavailable (release-asset channels not checked)"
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
    // The chosen source shadows the installed copies that are not the chosen one;
    // pantry reports the conflict, the owner's tool removes it.
    let solution_source = match &action {
        PinAction::Ok(source) => Some(*source),
        PinAction::SoarInstall(_) => Some("soar"),
        PinAction::AptInstall(_) => Some("apt"),
        PinAction::Unavailable(_) => None,
    };
    let mut shadowed: Vec<Shadow> = Vec::new();
    let mut push_shadow = |shadow: Shadow| {
        if !shadowed.iter().any(|existing| {
            existing.source == shadow.source
                && existing.repo == shadow.repo
                && existing.version == shadow.version
        }) {
            shadowed.push(shadow);
        }
    };
    match solution_source {
        Some("soar") => {
            if let Some(version) = apt_installed {
                push_shadow(Shadow {
                    source: "apt",
                    repo: None,
                    version: version.to_string(),
                });
            }
            for item in &installed_sorted {
                let chosen =
                    chosen_repo.as_deref() == Some(item.repo.as_str()) && item.version == desired;
                if !chosen {
                    push_shadow(Shadow {
                        source: "soar",
                        repo: Some(item.repo.clone()),
                        version: item.version.clone(),
                    });
                }
            }
        }
        Some("apt") => {
            for item in &installed_sorted {
                push_shadow(Shadow {
                    source: "soar",
                    repo: Some(item.repo.clone()),
                    version: item.version.clone(),
                });
            }
        }
        _ => {}
    }
    PinStatus {
        package: package.to_string(),
        desired: desired.to_string(),
        installed,
        action,
        shadowed,
    }
}

pub fn installed_summary(status: &PinStatus) -> String {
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
                "{} (remove manually: {})",
                shadow.label(),
                shadow.removal(&status.package)
            )
        })
        .collect();
    format!("{base} — shadowed: {}", shadows.join("; "))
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

    fn item(name: &str, repo: &str, version: &str) -> SoarItem {
        SoarItem {
            name: name.into(),
            repo: repo.into(),
            version: version.into(),
        }
    }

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
    fn rejects_mismatched_id_unknown_keys_and_duplicates() {
        let text = "id = \"other\"\n[pin]\nfoo = \"1.0\"\n";
        assert!(parse_profile(Path::new("/x/acme.toml"), text, false).is_err());
        let text = "[channel]\nsoar = []\n";
        assert!(parse_profile(Path::new("/x/acme.toml"), text, false).is_err());
        let text = "[pin]\nfoo = 1\n";
        assert!(parse_profile(Path::new("/x/acme.toml"), text, false).is_err());
        // duplicate pin keys fail closed (shared TOML parser)
        let text = "id = \"acme\"\nversion = \"1\"\nversion = \"2\"\n";
        assert!(parse_profile(Path::new("/x/acme.toml"), text, false).is_err());
        let text = "[pin]\nfoo = \"1.0\"\nfoo = \"2.0\"\n";
        assert!(parse_profile(Path::new("/x/acme.toml"), text, false).is_err());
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
    fn channel_lock_restricts_the_repo_and_blocks_fallback() {
        let policy = Policy {
            channels: vec![("foo".to_string(), "acme-core".to_string())],
            ..Default::default()
        };
        let configured = vec!["soarpkgs".to_string(), "pantry".to_string()];
        let items = vec![
            item("foo", "soarpkgs", "2.0"),
            item("foo", "acme-core", "1.0"),
        ];
        // desired 1.0 exists only in the locked repo → chosen there even though a newer
        // version exists elsewhere
        let status = decide(
            "foo",
            "1.0",
            Facts {
                soar_installed: &[],
                apt_installed: None,
                soar_items: Some(&items),
                apt_has: false,
            },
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
            Facts {
                soar_installed: &[],
                apt_installed: None,
                soar_items: Some(&items),
                apt_has: false,
            },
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
            Facts {
                soar_installed: &[],
                apt_installed: None,
                soar_items: Some(&items),
                apt_has: true,
            },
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
            Facts {
                soar_installed: &[],
                apt_installed: None,
                soar_items: Some(&items),
                apt_has: true,
            },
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
            Facts {
                soar_installed: &[],
                apt_installed: Some("2.0"),
                soar_items: Some(&items),
                apt_has: false,
            },
            &apt_policy,
            &configured,
        );
        assert_eq!(status.action, PinAction::Ok("apt"));
        let status = decide(
            "foo",
            "3.0",
            Facts {
                soar_installed: &[],
                apt_installed: None,
                soar_items: Some(&items),
                apt_has: false,
            },
            &apt_policy,
            &configured,
        );
        assert!(matches!(
            &status.action,
            PinAction::Unavailable(reason) if reason.contains("locked to apt")
        ));
    }

    #[test]
    fn locked_repo_is_not_satisfied_by_an_installed_copy_from_another_repo() {
        // Decision 0018 / AR-30: host has foo 2.0 from soarpkgs, the profile locks
        // foo to acme-core and pins 2.0 which acme-core carries.
        let policy = Policy {
            channels: vec![("foo".to_string(), "acme-core".to_string())],
            ..Default::default()
        };
        let configured = vec!["soarpkgs".to_string(), "pantry".to_string()];
        let installed = vec![item("foo", "soarpkgs", "2.0")];
        let items = vec![
            item("foo", "soarpkgs", "2.0"),
            item("foo", "acme-core", "2.0"),
        ];
        let status = decide(
            "foo",
            "2.0",
            Facts {
                soar_installed: &installed,
                apt_installed: None,
                soar_items: Some(&items),
                apt_has: false,
            },
            &policy,
            &configured,
        );
        // the lock is not bypassed: the foreign installed copy does not satisfy it
        assert_eq!(
            status.action,
            PinAction::SoarInstall("soar install foo@2.0:acme-core".into())
        );
        // the foreign installed copy is reported as shadowed, naming its repo
        assert_eq!(
            status.shadowed,
            vec![Shadow {
                source: "soar",
                repo: Some("soarpkgs".into()),
                version: "2.0".into(),
            }]
        );
        assert!(plan_line(&status)
            .contains("shadowed: soar 2.0 (soarpkgs) (remove manually: soar remove foo)"));

        // installed from the locked repo itself → ok, nothing shadowed
        let installed_in_repo = vec![item("foo", "acme-core", "2.0")];
        let status = decide(
            "foo",
            "2.0",
            Facts {
                soar_installed: &installed_in_repo,
                apt_installed: None,
                soar_items: Some(&items),
                apt_has: false,
            },
            &policy,
            &configured,
        );
        assert_eq!(status.action, PinAction::Ok("soar"));
        assert!(status.shadowed.is_empty());
    }

    #[test]
    fn reports_repo_vs_repo_shadowing_for_an_unlocked_pin() {
        // Host has libfoo 1.0 from soarpkgs; the profile pins libfoo 2.0 which acme-work
        // (a profile channel) carries → install from acme-work, soarpkgs copy shadowed.
        let policy = Policy {
            soar_channels: vec!["acme-work".to_string()],
            ..Default::default()
        };
        let configured = vec!["soarpkgs".to_string(), "pantry".to_string()];
        let installed = vec![item("libfoo", "soarpkgs", "1.0")];
        let items = vec![
            item("libfoo", "soarpkgs", "1.0"),
            item("libfoo", "soarpkgs", "2.0"),
            item("libfoo", "acme-work", "2.0"),
        ];
        let status = decide(
            "libfoo",
            "2.0",
            Facts {
                soar_installed: &installed,
                apt_installed: None,
                soar_items: Some(&items),
                apt_has: false,
            },
            &policy,
            &configured,
        );
        assert_eq!(
            status.action,
            PinAction::SoarInstall("soar install libfoo@2.0:acme-work".into())
        );
        assert_eq!(
            status.shadowed,
            vec![Shadow {
                source: "soar",
                repo: Some("soarpkgs".into()),
                version: "1.0".into(),
            }]
        );
        assert!(plan_line(&status).contains("shadowed: soar 1.0 (soarpkgs)"));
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
    fn decide_prefers_the_profile_version_and_reports_shadows() {
        let policy = Policy {
            soar_channels: vec!["acme-core".to_string()],
            ..Default::default()
        };
        let configured = vec!["soarpkgs".to_string(), "pantry".to_string()];
        let items = vec![
            item("foo", "pantry", "2.0"),
            item("foo", "acme-core", "2.0"),
        ];
        // apt has 1.0; the profile wants 2.0 → Soar install through the profile channel,
        // and the apt copy is reported as shadowed (pantry never removes it).
        let status = decide(
            "foo",
            "2.0",
            Facts {
                soar_installed: &[],
                apt_installed: Some("1.0"),
                soar_items: Some(&items),
                apt_has: false,
            },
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
                repo: None,
                version: "1.0".into()
            }]
        );
        assert!(plan_line(&status)
            .contains("shadowed: apt 1.0 (remove manually: sudo apt-get remove foo)"));

        // Already at the profile's version via Soar (from the profile channel): ok, apt
        // still shadowed.
        let soar_installed = vec![item("foo", "acme-core", "2.0")];
        let status = decide(
            "foo",
            "2.0",
            Facts {
                soar_installed: &soar_installed,
                apt_installed: Some("1.0"),
                soar_items: Some(&items),
                apt_has: false,
            },
            &policy,
            &configured,
        );
        assert_eq!(status.action, PinAction::Ok("soar"));
        assert_eq!(status.shadowed.len(), 1);

        // Only apt has the profile's version: apt is the action, the Soar copy shadowed.
        let soar_old = vec![item("foo", "acme-core", "2.0")];
        let status = decide(
            "foo",
            "3.0",
            Facts {
                soar_installed: &soar_old,
                apt_installed: None,
                soar_items: Some(&items),
                apt_has: true,
            },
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
                repo: Some("acme-core".into()),
                version: "2.0".into()
            }]
        );

        // Already at the profile's version via apt, with a Soar copy shadowed.
        let status = decide(
            "foo",
            "3.0",
            Facts {
                soar_installed: &soar_old,
                apt_installed: Some("3.0"),
                soar_items: Some(&items),
                apt_has: true,
            },
            &policy,
            &configured,
        );
        assert_eq!(status.action, PinAction::Ok("apt"));
        assert_eq!(status.shadowed.len(), 1);

        // No channel has the version: unavailable and it says what versions exist.
        let status = decide(
            "foo",
            "9.0",
            Facts {
                soar_installed: &[],
                apt_installed: None,
                soar_items: Some(&items),
                apt_has: false,
            },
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
            Facts {
                soar_installed: &[],
                apt_installed: None,
                soar_items: None,
                apt_has: false,
            },
            &policy,
            &configured,
        );
        assert!(matches!(
            &status.action,
            PinAction::Unavailable(reason) if reason.contains("soar unavailable")
        ));
    }

    #[test]
    fn decide_is_name_agnostic_for_library_packages() {
        // Decision 0016/0018: library packages are pinned/channelled/shadowed like apps.
        let policy = Policy {
            channels: vec![("libssl3".to_string(), "apt".to_string())],
            ..Default::default()
        };
        let configured = vec!["soarpkgs".to_string(), "pantry".to_string()];
        let installed = vec![item("libssl3", "soarpkgs", "3.5.1")];
        let status = decide(
            "libssl3",
            "3.5.0",
            Facts {
                soar_installed: &installed,
                apt_installed: None,
                soar_items: Some(&[]),
                apt_has: true,
            },
            &policy,
            &configured,
        );
        assert_eq!(
            status.action,
            PinAction::AptInstall("sudo apt-get install libssl3=3.5.0".into())
        );
        assert_eq!(
            status.shadowed,
            vec![Shadow {
                source: "soar",
                repo: Some("soarpkgs".into()),
                version: "3.5.1".into()
            }]
        );
        assert!(plan_line(&status).contains("remove manually: soar remove libssl3"));
    }

    #[test]
    fn installed_summary_is_order_independent() {
        let policy = Policy::default();
        let configured: Vec<String> = Vec::new();
        let installed = vec![item("foo", "zeta", "1.0"), item("foo", "alpha", "2.0")];
        let status = decide(
            "foo",
            "9.0",
            Facts {
                soar_installed: &installed,
                apt_installed: None,
                soar_items: Some(&[]),
                apt_has: false,
            },
            &policy,
            &configured,
        );
        // sorted by (repo, version) → alpha 2.0 is the reported installed copy
        assert_eq!(status.installed, Some(("2.0".to_string(), "soar")));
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
            item("foo", "pantry", "1.0"),
            item("foo", "soarpkgs", "1.0"),
            item("foo", "acme-core", "1.0"),
            item("foo", "acme-core", "2.0"),
        ];
        let chosen = best_soar_item(&items, "foo", "1.0", &policy, &configured).unwrap();
        assert_eq!(chosen.repo, "acme-core");
        assert_eq!(chosen.version, "1.0");
        assert!(best_soar_item(&items, "foo", "3.0", &policy, &configured).is_none());
    }

    #[test]
    fn best_item_tie_breaks_equal_rank_repos_deterministically() {
        let policy = Policy::default();
        let configured = vec!["soarpkgs".to_string(), "pantry".to_string()];
        // two unknown repos have the same rank key (3); unsorted input must not matter
        let a = vec![item("foo", "zeta", "1.0"), item("foo", "alpha", "1.0")];
        let b = vec![item("foo", "alpha", "1.0"), item("foo", "zeta", "1.0")];
        let picked_a = best_soar_item(&a, "foo", "1.0", &policy, &configured).unwrap();
        let picked_b = best_soar_item(&b, "foo", "1.0", &policy, &configured).unwrap();
        assert_eq!(picked_a.repo, "alpha");
        assert_eq!(picked_b.repo, "alpha");
    }
}
