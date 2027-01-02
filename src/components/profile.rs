//! Profile component: discovery, probing and delegation for shared app/version
//! profiles. The policy/decision logic is pure (`domain::profile`); this module reads
//! profiles through the filesystem facade and probes the channels through the process
//! facade (all locale-pinned, with typed outcomes — AR-29/AR-33).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use crate::components::{env, feed_service, fs, process};
use crate::contracts::env::Environment;
use crate::contracts::filesystem::FileSystem;
use crate::contracts::process::{CaptureOutcome, ProcessRunner};
use crate::contracts::services::{ChannelChecks, FeedService, ProfileService, ProfileSet};
use crate::domain::config::Config;
use crate::domain::json;
use crate::domain::profile::{
    self, decide, merge_channels, merge_pins, plan_line, Facts, PinAction, PinStatus, Policy,
    Profile, SoarItem,
};
use crate::registry::Registry;

pub struct ProfileComponent {
    registry: Arc<Registry>,
}

impl ProfileComponent {
    pub fn new(registry: Arc<Registry>) -> Self {
        Self { registry }
    }
}

/// `~/.config/pantry/profiles` (or `$XDG_CONFIG_HOME/pantry/profiles`).
fn profiles_dir(env: &dyn Environment) -> Option<PathBuf> {
    env.config_home()
        .map(|dir| dir.join("pantry").join("profiles"))
}

/// Soar's default package root (decision 0022): `~/.local/share/soar/packages`.
fn soar_default_packages_dir(env: &dyn Environment) -> Option<PathBuf> {
    env.home()
        .map(|home| home.join(".local/share/soar/packages"))
}

/// The package roots Soar reports for its installed packages (`installed_path` of
/// `soar info -j`, parent dir = the packages root). `Err(reason)` when soar or its
/// output is unavailable — the caller falls back to the default root.
fn soar_reported_packages_roots(process: &dyn ProcessRunner) -> Result<Vec<PathBuf>, String> {
    let text = run_capture(process, "soar", &["info", "-j"])?;
    let items = json::parse_items(&text)?;
    let mut roots: Vec<PathBuf> = Vec::new();
    for item in &items {
        if let Some(path) = json::optional_string(item, "installed_path") {
            if path.is_empty() {
                continue;
            }
            if let Some(root) = PathBuf::from(&path).parent().map(Path::to_path_buf) {
                if !roots.contains(&root) {
                    roots.push(root);
                }
            }
        }
    }
    roots.sort();
    Ok(roots)
}

/// Every package root to scan for installed channel profiles: the roots Soar itself
/// reports for its installed packages (so a configured/custom Soar root is followed),
/// plus Soar's default root as the fallback when soar reports none or is unavailable.
fn soar_packages_roots(env: &dyn Environment, process: &dyn ProcessRunner) -> Vec<PathBuf> {
    let mut roots = soar_reported_packages_roots(process).unwrap_or_default();
    if let Some(default_root) = soar_default_packages_dir(env) {
        if !roots.contains(&default_root) {
            roots.push(default_root);
        }
    }
    roots
}

fn collect_dir(
    fs: &dyn FileSystem,
    dir: &Path,
    installed: bool,
    out: &mut BTreeMap<String, Profile>,
    notes: &mut Vec<String>,
) -> Result<(), String> {
    let entries = match fs.read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("cannot read {}: {err}", dir.display())),
    };
    let mut paths: Vec<PathBuf> = entries
        .into_iter()
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("toml"))
        .collect();
    paths.sort();
    for path in paths {
        let text = fs
            .read_to_string(&path)
            .map_err(|err| format!("cannot read {}: {err}", path.display()))?;
        let profile = profile::parse_profile(&path, &text, installed)
            .map_err(|err| format!("{}: {err}", path.display()))?;
        match out.get(&profile.id) {
            Some(existing) if installed && existing.installed => {
                // two channel packages provide the same id: first sorted wins, reported
                notes.push(format!(
                    "conflict: profile '{}' provided by both {} and {} (using {})",
                    profile.id,
                    existing.path.display(),
                    profile.path.display(),
                    existing.path.display()
                ));
            }
            Some(existing)
                if !installed && existing.installed && existing.version != profile.version =>
            {
                let local = profile.version.as_deref().unwrap_or("no version");
                let installed_version = existing.version.as_deref().unwrap_or("no version");
                notes.push(format!(
                    "note: local profile '{}' version {local} shadows installed version {installed_version}",
                    profile.id
                ));
                out.insert(profile.id.clone(), profile);
            }
            _ => {
                if !installed || !out.contains_key(&profile.id) {
                    out.insert(profile.id.clone(), profile);
                }
            }
        }
    }
    Ok(())
}

fn load_all_with(
    fs: &dyn FileSystem,
    env: &dyn Environment,
    process: &dyn ProcessRunner,
) -> Result<ProfileSet, String> {
    let mut map: BTreeMap<String, Profile> = BTreeMap::new();
    let mut notes: Vec<String> = Vec::new();
    for packages in soar_packages_roots(env, process) {
        if let Ok(mut dirs) = fs.read_dir(&packages) {
            dirs.sort();
            for dir in dirs.into_iter().filter(|path| fs.is_dir(path)) {
                collect_dir(
                    fs,
                    &dir.join("share/pantry/profiles"),
                    true,
                    &mut map,
                    &mut notes,
                )?;
            }
        }
    }
    if let Some(dir) = profiles_dir(env) {
        collect_dir(fs, &dir, false, &mut map, &mut notes)?;
    }
    Ok(ProfileSet {
        profiles: map.into_values().collect(),
        notes,
    })
}

// ---------------------------------------------------------------------------
// Channel probes (typed outcomes: known vs unavailable-with-reason)
// ---------------------------------------------------------------------------

fn parse_soar_items(text: &str) -> Result<Vec<SoarItem>, String> {
    let items = json::parse_items(text)?;
    let mut out = Vec::new();
    for item in &items {
        out.push(SoarItem {
            name: json::required_string(item, "name")?,
            repo: json::required_string(item, "repo")?,
            version: json::required_string(item, "version")?,
        });
    }
    Ok(out)
}

fn parse_soar_repos(text: &str) -> Result<Vec<String>, String> {
    let items = json::parse_items(text)?;
    let mut out = Vec::new();
    for item in &items {
        out.push(json::required_string(item, "name")?);
    }
    Ok(out)
}

fn capture_reason(program: &str, outcome: &CaptureOutcome) -> String {
    match outcome {
        CaptureOutcome::NotFound => format!("{program} is not on PATH"),
        CaptureOutcome::Failed { detail, .. } => format!("{program} failed ({detail})"),
        CaptureOutcome::Success(_) => format!("{program} returned no usable output"),
    }
}

fn run_capture(
    process: &dyn ProcessRunner,
    program: &str,
    args: &[&str],
) -> Result<String, String> {
    match process.capture(program, args) {
        CaptureOutcome::Success(out) => Ok(out),
        other => Err(capture_reason(program, &other)),
    }
}

fn soar_query(process: &dyn ProcessRunner, package: &str) -> Result<Vec<SoarItem>, String> {
    let text = run_capture(process, "soar", &["query", package, "-j"])?;
    parse_soar_items(&text)
}

fn soar_installed(process: &dyn ProcessRunner) -> Result<Vec<SoarItem>, String> {
    let text = run_capture(process, "soar", &["info", "-j"])?;
    parse_soar_items(&text)
}

fn soar_repos(process: &dyn ProcessRunner) -> Result<Vec<String>, String> {
    let text = run_capture(process, "soar", &["repo", "list", "-j"])?;
    parse_soar_repos(&text)
}

fn dpkg_version(process: &dyn ProcessRunner, package: &str) -> Result<Option<String>, String> {
    match process.capture("dpkg-query", &["-W", "-f=${Version}", package]) {
        CaptureOutcome::Success(text) => {
            let version = text.trim().to_string();
            Ok((!version.is_empty()).then_some(version))
        }
        CaptureOutcome::NotFound => Err("dpkg-query is not on PATH".into()),
        CaptureOutcome::Failed { detail, .. } => {
            // dpkg-query exits non-zero when the package is simply not installed
            if detail.contains("is not installed") || detail.contains("no packages found") {
                Ok(None)
            } else {
                Err(format!("dpkg-query failed ({detail})"))
            }
        }
    }
}

fn apt_has_version(
    process: &dyn ProcessRunner,
    package: &str,
    version: &str,
) -> Result<bool, String> {
    let text = match process.capture("apt-cache", &["policy", package]) {
        CaptureOutcome::Success(text) => text,
        CaptureOutcome::NotFound => return Err("apt-cache is not on PATH".into()),
        CaptureOutcome::Failed { detail, .. } => {
            return Err(format!("apt-cache failed ({detail})"));
        }
    };
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(candidate) = trimmed.strip_prefix("Candidate:") {
            if candidate.trim() == version {
                return Ok(true);
            }
            continue;
        }
        let first = trimmed.trim_start_matches('*').trim_start();
        let token = first.split_whitespace().next().unwrap_or("");
        if token == version {
            return Ok(true);
        }
    }
    Ok(false)
}

fn evaluate_with(
    process: &dyn ProcessRunner,
    pins: &[(String, String)],
    policy: &Policy,
) -> Vec<PinStatus> {
    let configured = soar_repos(process).unwrap_or_default();
    let installed_result = soar_installed(process);
    let mut queries: BTreeMap<String, Result<Vec<SoarItem>, String>> = BTreeMap::new();
    let empty: Vec<SoarItem> = Vec::new();
    let mut out = Vec::new();
    for (package, desired) in pins {
        let (soar_copies, installed_probe) = match &installed_result {
            Ok(items) => {
                let copies: Vec<SoarItem> = items
                    .iter()
                    .filter(|item| item.name.eq_ignore_ascii_case(package))
                    .cloned()
                    .collect();
                (copies.clone(), ProbeSource::Known(copies))
            }
            Err(reason) => (empty.clone(), ProbeSource::Unavailable(reason.clone())),
        };
        let apt_probe = dpkg_version(process, package);
        let apt_version = match &apt_probe {
            Ok(version) => version.clone(),
            Err(_) => None,
        };
        // Only skip the query when the pin is already satisfied by a known copy.
        let satisfied = match policy.channel(package) {
            Some("apt") => apt_version.as_deref() == Some(desired.as_str()),
            Some(repo) => soar_copies
                .iter()
                .any(|item| item.version == *desired && item.repo == repo),
            None => {
                soar_copies.iter().any(|item| item.version == *desired)
                    || apt_version.as_deref() == Some(desired.as_str())
            }
        };
        let query_result: Result<Vec<SoarItem>, String> = if satisfied {
            Ok(Vec::new())
        } else {
            queries
                .entry(package.clone())
                .or_insert_with(|| soar_query(process, package))
                .clone()
        };
        let soar_items_probe = match &query_result {
            Ok(items) => QuerySource::Known(items.as_slice()),
            Err(reason) => QuerySource::Unavailable(reason.clone()),
        };
        let apt_has_probe = match apt_has_version(process, package, desired) {
            Ok(has) => AptSource::Known(has),
            Err(reason) => AptSource::Unavailable(reason),
        };
        let facts = FactsAdapter {
            soar_installed: installed_probe,
            apt_installed: apt_probe,
            soar_items: soar_items_probe,
            apt_has: apt_has_probe,
        };
        out.push(facts.decide(package, desired, policy, &configured));
    }
    out
}

enum ProbeSource {
    Known(Vec<SoarItem>),
    Unavailable(String),
}

enum QuerySource<'a> {
    Known(&'a [SoarItem]),
    Unavailable(String),
}

enum AptSource {
    Known(bool),
    Unavailable(String),
}

struct FactsAdapter<'a> {
    soar_installed: ProbeSource,
    apt_installed: Result<Option<String>, String>,
    soar_items: QuerySource<'a>,
    apt_has: AptSource,
}

impl FactsAdapter<'_> {
    fn decide(
        &self,
        package: &str,
        desired: &str,
        policy: &Policy,
        configured: &[String],
    ) -> PinStatus {
        let soar_installed_slice: &[SoarItem] = match &self.soar_installed {
            ProbeSource::Known(items) => items.as_slice(),
            ProbeSource::Unavailable(_) => &[],
        };
        let soar_items_opt: Option<&[SoarItem]> = match &self.soar_items {
            QuerySource::Known(items) => Some(items),
            QuerySource::Unavailable(_) => None,
        };
        let facts = Facts {
            soar_installed: soar_installed_slice,
            apt_installed: self.apt_installed.as_ref().ok().and_then(|v| v.as_deref()),
            soar_items: soar_items_opt,
            apt_has: match &self.apt_has {
                AptSource::Known(has) => *has,
                AptSource::Unavailable(_) => false,
            },
        };
        let mut status = decide(package, desired, facts, policy, configured);
        // Typed degradation (AR-33): carry probe failures into the reported reason and
        // never report "not installed" when the installed-state probe itself failed.
        let mut notes: Vec<String> = Vec::new();
        if let ProbeSource::Unavailable(reason) = &self.soar_installed {
            notes.push(format!("soar installed state unavailable ({reason})"));
        }
        if let Err(reason) = &self.apt_installed {
            notes.push(format!("apt installed state unavailable ({reason})"));
        }
        if let QuerySource::Unavailable(reason) = &self.soar_items {
            if matches!(status.action, PinAction::Unavailable(_)) {
                notes.push(format!("soar query unavailable ({reason})"));
            }
        }
        if let AptSource::Unavailable(reason) = &self.apt_has {
            if matches!(status.action, PinAction::Unavailable(_)) {
                notes.push(format!("apt candidate unavailable ({reason})"));
            }
        }
        if !notes.is_empty() {
            match &status.action {
                PinAction::Unavailable(reason) => {
                    let reason = reason.clone();
                    status.action =
                        PinAction::Unavailable(format!("{reason}; {}", notes.join("; ")));
                }
                PinAction::Ok(_) | PinAction::SoarInstall(_) | PinAction::AptInstall(_) => {
                    // no action change; note is attached to the installed summary instead
                    if status.installed.is_none() && !notes.is_empty() {
                        status.installed =
                            Some((format!("unknown ({})", notes.join("; ")), "unknown"));
                    }
                }
            }
        }
        status
    }
}

// ---------------------------------------------------------------------------
// Channel checks
// ---------------------------------------------------------------------------

fn channel_checks_with(
    process: &dyn ProcessRunner,
    feed_service: &dyn FeedService,
    profile: &Profile,
) -> ChannelChecks {
    let mut lines = Vec::new();
    let mut satisfied = true;
    if !profile.soar_channels.is_empty() {
        match soar_repos(process) {
            Ok(configured) => {
                for channel in &profile.soar_channels {
                    if configured.contains(channel) {
                        lines.push(format!("  soar {channel} — configured"));
                    } else {
                        satisfied = false;
                        lines.push(format!(
                            "  soar {channel} — NOT configured in soar (soar repo add …; then soar sync)"
                        ));
                    }
                }
            }
            Err(reason) => {
                satisfied = false;
                for channel in &profile.soar_channels {
                    lines.push(format!("  soar {channel} — unavailable ({reason})"));
                }
            }
        }
    }
    if !profile.feeds.is_empty() {
        match feed_service.load_definitions() {
            Ok(defs) => {
                let feed_ids: Vec<String> = defs.into_iter().map(|d| d.id).collect();
                for feed in &profile.feeds {
                    if feed_ids.contains(feed) {
                        lines.push(format!("  feeds {feed} — declared"));
                    } else {
                        satisfied = false;
                        lines.push(format!(
                            "  feeds {feed} — NOT a declared feed (pantry feeds audit for the declared ids)"
                        ));
                    }
                }
            }
            Err(reason) => {
                satisfied = false;
                for feed in &profile.feeds {
                    lines.push(format!("  feeds {feed} — unavailable ({reason})"));
                }
            }
        }
    }
    ChannelChecks { lines, satisfied }
}

impl ProfileService for ProfileComponent {
    fn load_all(&self) -> Result<ProfileSet, String> {
        let fs = fs(&self.registry)?;
        let env = env(&self.registry)?;
        let process = process(&self.registry)?;
        load_all_with(&*fs, &*env, &*process)
    }

    fn local_profiles_dir(&self) -> Option<PathBuf> {
        let env = env(&self.registry).ok()?;
        profiles_dir(&*env)
    }

    fn effective(&self, config: &Config) -> Result<Policy, String> {
        let set = self.load_all()?;
        Ok(profile::effective_policy(config, &set.profiles))
    }

    fn evaluate(&self, pins: &[(String, String)], policy: &Policy) -> Vec<PinStatus> {
        let Ok(process) = process(&self.registry) else {
            return Vec::new();
        };
        evaluate_with(&*process, pins, policy)
    }

    fn channel_checks(&self, profile: &Profile) -> ChannelChecks {
        let Ok(process) = process(&self.registry) else {
            return ChannelChecks {
                lines: vec!["  channels — unavailable (process runner missing)".into()],
                satisfied: false,
            };
        };
        let Ok(feeds) = feed_service(&self.registry) else {
            return ChannelChecks {
                lines: vec!["  channels — unavailable (feed service missing)".into()],
                satisfied: false,
            };
        };
        channel_checks_with(&*process, &*feeds, profile)
    }

    fn apply(&self, id: &str, config: &Config, dry_run: bool) -> ExitCode {
        let set = match self.load_all() {
            Ok(set) => set,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::from(1);
            }
        };
        let Some(profile) = set.profiles.into_iter().find(|profile| profile.id == id) else {
            eprintln!("error: profile '{id}' not found");
            eprintln!("hint: run 'pantry profile list'");
            return ExitCode::from(1);
        };
        let Ok(process) = process(&self.registry) else {
            eprintln!("error: process runner capability is not registered");
            return ExitCode::from(1);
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
        let checks = self.channel_checks(&profile);
        if !checks.lines.is_empty() {
            say("channels".to_string());
            for line in &checks.lines {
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
        let statuses = evaluate_with(&*process, &pins, &policy);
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
                        match process.run_inherit("soar", &["install", "-y", spec_arg]) {
                            crate::contracts::process::RunOutcome::Exited {
                                success: true, ..
                            } => ok += 1,
                            crate::contracts::process::RunOutcome::Exited {
                                success: false,
                                status,
                            } => {
                                failed += 1;
                                say(format!("  result: FAILED ({status})"));
                            }
                            crate::contracts::process::RunOutcome::NotFound => {
                                failed += 1;
                                say("  result: FAILED (soar is not on PATH)".to_string());
                            }
                            crate::contracts::process::RunOutcome::Error(err) => {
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
        for line in profile::override_lines(&overrides) {
            say(format!("  note: {line}"));
        }
        for line in profile::channel_override_lines(&channel_overrides) {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::env::Environment;
    use crate::facades::filesystem::StdFilesystem;

    #[test]
    fn parses_soar_items_fail_closed() {
        let text = r#"{"items":[{"name":"ventoy","repo":"pantry","version":"1.1.19"},{"name":"ventoy","repo":"soarpkgs","version":"1.1.19-1"}],"total":2}"#;
        let items = parse_soar_items(text).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].repo, "pantry");
        assert_eq!(items[1].version, "1.1.19-1");

        // truncated / malformed output is an error, not a partial list (AR-31)
        assert!(parse_soar_items(r#"{"items":[{"name":"a","repo":"r","version":"1"}"#).is_err());
        assert!(parse_soar_items(r#"{"items":[{"name":"a"}]}"#).is_err());
        assert!(parse_soar_items("not json").is_err());
    }

    #[test]
    fn parses_repo_names() {
        let text = r#"{"items":[{"name":"soarpkgs"},{"name":"pantry"},{"name":"acme-work"}]}"#;
        assert_eq!(
            parse_soar_repos(text).unwrap(),
            vec!["soarpkgs", "pantry", "acme-work"]
        );
    }

    #[test]
    fn discovery_reports_duplicate_installed_profiles_and_shadowing() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let home = std::env::temp_dir().join(format!(
            "pantry-profile-discovery-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&home);
        let pkg_a = home.join(".local/share/soar/packages/pkg-a/share/pantry/profiles");
        let pkg_b = home.join(".local/share/soar/packages/pkg-b/share/pantry/profiles");
        let local = home.join(".config/pantry/profiles");
        std::fs::create_dir_all(&pkg_a).unwrap();
        std::fs::create_dir_all(&pkg_b).unwrap();
        std::fs::create_dir_all(&local).unwrap();
        // the layout is Soar's default: ~/.local/share/soar/packages/*/share/pantry/profiles
        std::fs::write(
            pkg_a.join("corp.toml"),
            "version = \"1\"\n[pin]\nfoo = \"1.0\"\n",
        )
        .unwrap();
        std::fs::write(
            pkg_b.join("corp.toml"),
            "version = \"2\"\n[pin]\nfoo = \"2.0\"\n",
        )
        .unwrap();
        std::fs::write(
            local.join("corp.toml"),
            "version = \"3\"\n[pin]\nfoo = \"3.0\"\n",
        )
        .unwrap();

        let fs = StdFilesystem;
        let mut env = IsoEnv::default();
        env.set("HOME", &home.display().to_string());
        let process = StubProcess::empty();
        let set = load_all_with(&fs, &env, &process).unwrap();
        // local shadows the installed copy; installed conflict and version shadowing reported
        assert_eq!(set.profiles.len(), 1);
        assert_eq!(set.profiles[0].pins[0].1, "3.0");
        assert!(
            set.notes
                .iter()
                .any(|n| n.contains("conflict: profile 'corp' provided by both")),
            "{:?}",
            set.notes
        );
        assert!(
            set.notes
                .iter()
                .any(|n| n
                    .contains("note: local profile 'corp' version 3 shadows installed version 1")),
            "{:?}",
            set.notes
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn discovery_follows_the_root_soar_reports_for_its_packages() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let home = std::env::temp_dir().join(format!(
            "pantry-profile-root-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&home);
        // a custom Soar root, outside the default ~/.local/share/soar/packages
        let pkg_dir = home.join("custom-soar/packages/corp-1.0-abc");
        let profiles = pkg_dir.join("share/pantry/profiles");
        std::fs::create_dir_all(&profiles).unwrap();
        std::fs::write(profiles.join("corp.toml"), "[pin]\nfoo = \"1.0\"\n").unwrap();
        let info = format!(
            r#"{{"items":[{{"name":"corp","repo":"acme","version":"1.0","installed_path":"{}"}}]}}"#,
            pkg_dir.display()
        );
        let fs = StdFilesystem;
        let mut env = IsoEnv::default();
        env.set("HOME", &home.display().to_string());
        let process = StubProcess::with_info(&info);
        let set = load_all_with(&fs, &env, &process).unwrap();
        assert_eq!(set.profiles.len(), 1, "{:?}", set.profiles);
        assert_eq!(set.profiles[0].id, "corp");
        assert!(set.profiles[0].installed);
        assert!(set.profiles[0].path.starts_with(&pkg_dir));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Process double that reports no installed packages (default fixture shape).
    struct StubProcess {
        soar_info: String,
    }

    impl StubProcess {
        fn empty() -> Self {
            Self {
                soar_info: r#"{"items":[]}"#.to_string(),
            }
        }
        fn with_info(soar_info: &str) -> Self {
            Self {
                soar_info: soar_info.to_string(),
            }
        }
    }

    impl ProcessRunner for StubProcess {
        fn capture(&self, program: &str, args: &[&str]) -> CaptureOutcome {
            if program == "soar" && args == ["info", "-j"] {
                CaptureOutcome::Success(self.soar_info.clone())
            } else {
                CaptureOutcome::NotFound
            }
        }
        fn run_inherit(
            &self,
            _program: &str,
            _args: &[&str],
        ) -> crate::contracts::process::RunOutcome {
            crate::contracts::process::RunOutcome::NotFound
        }
    }

    /// Isolated environment double for tests (HOME override, no XDG).
    #[derive(Default)]
    struct IsoEnv {
        vars: std::collections::HashMap<String, String>,
    }

    impl IsoEnv {
        fn set(&mut self, key: &str, value: &str) {
            self.vars.insert(key.to_string(), value.to_string());
        }
    }

    impl Environment for IsoEnv {
        fn var(&self, key: &str) -> Option<String> {
            self.vars.get(key).cloned()
        }
        fn var_os(&self, key: &str) -> Option<std::ffi::OsString> {
            self.vars.get(key).map(std::ffi::OsString::from)
        }
        fn home(&self) -> Option<PathBuf> {
            self.var("HOME").map(PathBuf::from)
        }
        fn config_home(&self) -> Option<PathBuf> {
            self.var("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| self.home().map(|h| h.join(".config")))
        }
        fn current_dir(&self) -> Option<PathBuf> {
            None
        }
        fn current_exe(&self) -> Option<PathBuf> {
            None
        }
        fn arch(&self) -> &'static str {
            "x86_64"
        }
        fn now_unix_secs(&self) -> u64 {
            0
        }
    }
}
