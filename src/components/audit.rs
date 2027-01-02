//! Audit component: read-only survey of software no channel manages. Scanning reads
//! through the filesystem facade; dpkg ownership and Soar's local index are probed
//! through the process facade with typed outcomes (a failing tool is reported, never
//! silently read as "unowned" / "no recipe" — AR-33).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::components::{env, feed_service, fs, process, profile_service};
use crate::contracts::env::Environment;
use crate::contracts::filesystem::FileSystem;
use crate::contracts::process::{CaptureOutcome, ProcessRunner};
use crate::contracts::services::AuditService;
use crate::domain::audit::{
    desktop_exec, display, is_appimage_magic, name_candidates, request_url_full, suggestion_for,
    wrong_match_url, Item, Kind, SoarMatch,
};
use crate::domain::json;
use crate::registry::Registry;

pub struct AuditComponent {
    registry: Arc<Registry>,
}

impl AuditComponent {
    pub fn new(registry: Arc<Registry>) -> Self {
        Self { registry }
    }
}

fn command_on_path(fs: &dyn FileSystem, env: &dyn Environment, name: &str) -> bool {
    let Some(paths) = env.var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| fs.is_file(&dir.join(name)))
}

/// Paths reported as owned by a dpkg package. Typed: `Err(reason)` when the probe
/// itself failed, so the caller reports it instead of claiming everything is unmanaged.
fn dpkg_owned(process: &dyn ProcessRunner, paths: &[PathBuf]) -> Result<HashSet<PathBuf>, String> {
    if paths.is_empty() {
        return Ok(HashSet::new());
    }
    let mut args: Vec<String> = vec!["-S".to_string()];
    for path in paths {
        args.push(path.display().to_string());
    }
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let parse = |stdout: &str| -> HashSet<PathBuf> {
        let mut owned = HashSet::new();
        for line in stdout.lines() {
            if let Some((_, path)) = line.rsplit_once(": ") {
                owned.insert(PathBuf::from(path.trim()));
            }
        }
        owned
    };
    match process.capture("dpkg-query", &arg_refs) {
        CaptureOutcome::Success(stdout) => Ok(parse(&stdout)),
        CaptureOutcome::NotFound => Err("dpkg-query is not on PATH".into()),
        CaptureOutcome::Failed { detail, stdout } => {
            // dpkg-query -S exits non-zero when any path is unowned, but still prints the
            // owned matches; a genuine database failure says something else.
            if detail.contains("no path found matching") || detail.contains("no path found") {
                Ok(parse(&stdout))
            } else {
                Err(format!("dpkg-query failed ({detail})"))
            }
        }
    }
}

fn is_appimage(fs: &dyn FileSystem, path: &Path) -> bool {
    fs.read_head(path, 11)
        .map(|head| is_appimage_magic(&head))
        .unwrap_or(false)
}

fn appimage_item(path: PathBuf) -> Item {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("appimage");
    let label = name.strip_suffix(".AppImage").unwrap_or(name).to_string();
    Item {
        kind: Kind::AppImage,
        candidates: name_candidates(&label),
        path,
        label,
    }
}

/// An unmanaged executable candidate: not `pantry`/`soar` themselves, not a link into the
/// Soar package tree, executable. Returns the path and its resolved target when it differs.
fn exec_candidate(
    fs: &dyn FileSystem,
    path: &Path,
    home: &Path,
) -> Option<(PathBuf, Option<PathBuf>)> {
    let base = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if base == "pantry" || base == "soar" {
        return None;
    }
    let resolved = fs.canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if resolved
        .to_string_lossy()
        .starts_with(&format!("{}/", home.join(".local/share/soar").display()))
    {
        return None;
    }
    if !fs.is_executable(&resolved) {
        return None;
    }
    Some((path.to_path_buf(), (resolved != path).then_some(resolved)))
}

#[derive(Debug, Clone)]
enum QueryOutcome {
    Match(SoarMatch),
    NoMatch,
    Unavailable(String),
}

fn run_soar_query(process: &dyn ProcessRunner, candidate: &str) -> QueryOutcome {
    let text = match process.capture("soar", &["query", candidate, "-j"]) {
        CaptureOutcome::Success(text) => text,
        CaptureOutcome::NotFound => return QueryOutcome::Unavailable("soar is not on PATH".into()),
        CaptureOutcome::Failed { detail, .. } => {
            return QueryOutcome::Unavailable(format!("soar query failed ({detail})"));
        }
    };
    let items = match json::parse_items(&text) {
        Ok(items) => items,
        Err(err) => {
            return QueryOutcome::Unavailable(format!("unparseable soar query output ({err})"));
        }
    };
    let mut repos: Vec<String> = Vec::new();
    let mut versions: Vec<String> = Vec::new();
    let mut name: Option<String> = None;
    for item in &items {
        let Some(item_name) = json::optional_string(item, "name") else {
            continue;
        };
        if !item_name.eq_ignore_ascii_case(candidate) {
            continue;
        }
        name = Some(item_name);
        if let Some(repo) = json::optional_string(item, "repo") {
            if !repos.contains(&repo) {
                repos.push(repo);
            }
        }
        if let Some(version) = json::optional_string(item, "version") {
            if !versions.contains(&version) {
                versions.push(version);
            }
        }
    }
    match name {
        Some(name) => QueryOutcome::Match(SoarMatch {
            name,
            repos,
            versions,
        }),
        None => QueryOutcome::NoMatch,
    }
}

fn serve_query(
    process: &dyn ProcessRunner,
    cache: &mut HashMap<String, QueryOutcome>,
    candidate: &str,
) -> QueryOutcome {
    if let Some(hit) = cache.get(candidate) {
        return hit.clone();
    }
    let result = run_soar_query(process, candidate);
    cache.insert(candidate.to_string(), result.clone());
    result
}

fn count_flatpak_apps(fs: &dyn FileSystem, home: &Path) -> usize {
    let mut count = 0;
    for dir in [
        home.join(".local/share/flatpak/app"),
        PathBuf::from("/var/lib/flatpak/app"),
    ] {
        if let Ok(entries) = fs.read_dir(&dir) {
            count += entries.iter().filter(|path| fs.is_dir(path)).count();
        }
    }
    count
}

fn count_snap_apps(fs: &dyn FileSystem) -> usize {
    let Ok(entries) = fs.read_dir(Path::new("/var/lib/snapd/snaps")) else {
        return 0;
    };
    let mut names: HashSet<String> = HashSet::new();
    for entry in entries {
        let name = entry
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some(stem) = name.strip_suffix(".snap") {
            let base = stem.rsplit_once('_').map(|(base, _)| base).unwrap_or(stem);
            names.insert(base.to_string());
        }
    }
    names.len()
}

impl AuditService for AuditComponent {
    fn run(&self, verbose: bool) -> Result<(), String> {
        let fs = fs(&self.registry)?;
        let env = env(&self.registry)?;
        let process = process(&self.registry)?;
        let config_service = crate::components::config_service(&self.registry)?;
        let profile_service = profile_service(&self.registry)?;
        let feed_service = feed_service(&self.registry)?;

        let home = env.home().ok_or_else(|| "HOME is not set".to_string())?;
        let config = config_service.load().map_err(|err| {
            format!("{err}\nhint: run 'pantry config test' or 'pantry config fresh'")
        })?;
        let policy = profile_service.effective(&config).map_err(|err| {
            format!("{err}\nhint: run 'pantry profile list' or 'pantry profile test <id>'")
        })?;

        let mut items: Vec<Item> = Vec::new();
        let mut owned_paths: Vec<PathBuf> = Vec::new();
        let mut opt_candidates: Vec<PathBuf> = Vec::new();
        let mut exec_candidates: Vec<PathBuf> = Vec::new();
        let mut desktop_candidates: Vec<(PathBuf, String, PathBuf)> = Vec::new();

        // AppImages in the usual hand-install places.
        for rel in [
            "Desktop",
            "Downloads",
            "Apps",
            "Applications",
            ".local/bin",
            "bin",
        ] {
            let dir = home.join(rel);
            let Ok(entries) = fs.read_dir(&dir) else {
                continue;
            };
            for path in entries {
                if !fs.is_file(&path) {
                    continue;
                }
                let is_named = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.to_ascii_lowercase().ends_with(".appimage"));
                if is_named || is_appimage(&*fs, &path) {
                    items.push(appimage_item(path));
                }
            }
        }

        // /opt directories not owned by dpkg.
        if let Ok(entries) = fs.read_dir(Path::new("/opt")) {
            for path in entries {
                if fs.is_dir(&path) {
                    opt_candidates.push(path);
                }
            }
        }
        owned_paths.extend(opt_candidates.iter().cloned());

        // User desktop entries whose command is an absolute path outside dpkg/soar.
        let apps_dir = home.join(".local/share/applications");
        if let Ok(entries) = fs.read_dir(&apps_dir) {
            for path in entries {
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let Ok(text) = fs.read_to_string(&path) else {
                    continue;
                };
                let Some((name, Some(command))) = desktop_exec(&text) else {
                    continue;
                };
                let target = PathBuf::from(&command);
                if !fs.exists(&target)
                    || command
                        .starts_with(&format!("{}/", home.join(".local/share/soar").display()))
                {
                    continue;
                }
                owned_paths.push(target.clone());
                desktop_candidates.push((path, name, target));
            }
        }

        // Executables in the standard Debian bin dirs (user-level `~/.local/sbin` included).
        let bin_dirs = [
            home.join(".local/bin"),
            home.join(".local/sbin"),
            home.join("bin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/usr/local/sbin"),
        ];
        for dir in &bin_dirs {
            let Ok(entries) = fs.read_dir(dir) else {
                continue;
            };
            for path in entries {
                if !fs.is_file(&path) {
                    continue;
                }
                if let Some((candidate, resolved)) = exec_candidate(&*fs, &path, &home) {
                    exec_candidates.push(candidate);
                    if let Some(resolved) = resolved {
                        owned_paths.push(resolved);
                    }
                }
            }
        }

        // Extra scan locations from host config `[audit] paths` (~ expands to $HOME).
        for entry in &config.scan_paths {
            let Some(dir) = crate::domain::config::expand_home(entry, Some(&home)) else {
                continue;
            };
            let Ok(entries) = fs.read_dir(&dir) else {
                continue;
            };
            for path in entries {
                if !fs.is_file(&path) {
                    continue;
                }
                let is_named = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.to_ascii_lowercase().ends_with(".appimage"));
                if is_named || is_appimage(&*fs, &path) {
                    items.push(appimage_item(path));
                } else if let Some((candidate, resolved)) = exec_candidate(&*fs, &path, &home) {
                    exec_candidates.push(candidate);
                    if let Some(resolved) = resolved {
                        owned_paths.push(resolved);
                    }
                }
            }
        }
        owned_paths.extend(exec_candidates.iter().cloned());

        // Ownership probe (typed: a failing dpkg-query is reported, not read as "unowned").
        let owned_probe = dpkg_owned(&*process, &owned_paths);
        let owned: HashSet<PathBuf> = owned_probe.clone().unwrap_or_default();
        let ownership_note = owned_probe.err();

        if ownership_note.is_none() {
            // /opt items not dpkg-owned.
            for path in &opt_candidates {
                if owned.contains(path) {
                    continue;
                }
                let label = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_string();
                items.push(Item {
                    kind: Kind::OptDir,
                    candidates: name_candidates(&label),
                    path: path.clone(),
                    label,
                });
            }

            // Desktop entries: skip ones pointing into an already reported /opt dir or AppImage.
            let opt_reported: Vec<PathBuf> = items.iter().map(|i| i.path.clone()).collect();
            let appimages_reported: Vec<PathBuf> = items
                .iter()
                .filter(|i| i.kind == Kind::AppImage)
                .map(|i| i.path.clone())
                .collect();
            for (entry_path, name, target) in &desktop_candidates {
                if owned.contains(target) {
                    continue;
                }
                if opt_reported
                    .iter()
                    .filter(|p| Some(p.as_path()) != Some(entry_path.as_path()))
                    .any(|opt| target.starts_with(opt))
                {
                    continue;
                }
                if appimages_reported.iter().any(|p| p == target) {
                    continue;
                }
                let label = if name.is_empty() {
                    target
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("desktop entry")
                        .to_string()
                } else {
                    name.clone()
                };
                let mut candidates = name_candidates(&label);
                let mut extra_sources: Vec<String> = Vec::new();
                if let Some(name) = target.file_name().and_then(|n| n.to_str()) {
                    extra_sources.push(name.to_string());
                }
                let mut cursor = target.parent();
                for _ in 0..2 {
                    if let Some(dir) = cursor {
                        if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
                            extra_sources.push(name.to_string());
                        }
                        cursor = dir.parent();
                    }
                }
                for source in &extra_sources {
                    for candidate in name_candidates(source) {
                        if !candidates.contains(&candidate) {
                            candidates.push(candidate);
                        }
                    }
                }
                items.push(Item {
                    kind: Kind::DesktopEntry,
                    candidates,
                    path: entry_path.clone(),
                    label,
                });
            }

            // Executables not dpkg-owned and not symlinks into a reported /opt dir.
            for path in &exec_candidates {
                if owned.contains(path) {
                    continue;
                }
                let resolved = fs.canonicalize(path).unwrap_or_else(|_| path.clone());
                if owned.contains(&resolved) {
                    continue;
                }
                if opt_reported
                    .iter()
                    .filter(|p| fs.is_dir(p) || p.display().to_string().starts_with("/opt/"))
                    .any(|opt| resolved.starts_with(opt))
                {
                    continue;
                }
                let label = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_string();
                items.push(Item {
                    kind: Kind::Executable,
                    candidates: name_candidates(&label),
                    path: path.clone(),
                    label,
                });
            }
        }

        // Config ignore filter.
        let mut ignored: Vec<&Item> = Vec::new();
        let mut kept: Vec<Item> = Vec::new();
        for item in &items {
            if policy.is_ignored(&item.path, &item.label, Some(&home)) {
                ignored.push(item);
            } else {
                kept.push(item.clone());
            }
        }
        let mut items = kept;
        items.sort_by(|a, b| (a.kind, &a.path).cmp(&(b.kind, &b.path)));

        let soar_present = command_on_path(&*fs, &*env, "soar");
        let mut cache: HashMap<String, QueryOutcome> = HashMap::new();
        let mut matches: Vec<QueryOutcome> = Vec::with_capacity(items.len());
        for item in &items {
            let mut found = QueryOutcome::NoMatch;
            if soar_present {
                for candidate in &item.candidates {
                    match serve_query(&*process, &mut cache, candidate) {
                        QueryOutcome::Match(hit) => {
                            found = QueryOutcome::Match(hit);
                            break;
                        }
                        QueryOutcome::Unavailable(reason) => {
                            found = QueryOutcome::Unavailable(reason);
                            break;
                        }
                        QueryOutcome::NoMatch => {}
                    }
                }
            }
            matches.push(found);
        }

        // ---- report ----
        println!("pantry audit — software not managed by apt, Soar or pantry feeds");
        println!();
        if let Some(reason) = &ownership_note {
            println!("dpkg ownership unavailable ({reason}) — /opt, desktop and executable classification skipped");
            println!();
        }
        for id in &policy.missing {
            println!("profile: active profile '{id}' not found — run 'pantry profile list'");
        }
        if !policy.missing.is_empty() {
            println!();
        }
        if !policy.pins.is_empty() {
            println!("Pinned versions ({})", policy.pins.len());
            for status in profile_service.evaluate(&policy.pins, &policy) {
                println!("  {}", crate::domain::profile::plan_line(&status));
            }
            for line in crate::domain::profile::override_lines(&policy.overrides) {
                println!("  note: {line}");
            }
            for line in crate::domain::profile::channel_override_lines(&policy.channel_overrides) {
                println!("  note: {line}");
            }
            println!();
        }

        if items.is_empty() {
            println!("nothing unmanaged found");
        } else {
            if !soar_present {
                println!("availability not checked — soar is not on PATH");
                println!();
            }
            let mut groups: BTreeMap<Kind, Vec<usize>> = BTreeMap::new();
            for (index, item) in items.iter().enumerate() {
                groups.entry(item.kind).or_default().push(index);
            }
            for (kind, indices) in &groups {
                println!("{} ({})", kind.group(), indices.len());
                for &index in indices {
                    let item = &items[index];
                    let shown = display(&item.path, &home);
                    let label_note = if item.label.is_empty()
                        || item.path.file_name().and_then(|n| n.to_str())
                            == Some(item.label.as_str())
                    {
                        String::new()
                    } else {
                        format!(" ({})", item.label)
                    };
                    let suggestion = match &matches[index] {
                        QueryOutcome::Unavailable(reason) => {
                            format!("availability unavailable ({reason})")
                        }
                        QueryOutcome::Match(hit) => {
                            suggestion_for(item, Some(hit), &policy, soar_present)
                        }
                        QueryOutcome::NoMatch => suggestion_for(item, None, &policy, soar_present),
                    };
                    if suggestion.is_empty() {
                        println!("  {shown}{label_note}");
                    } else {
                        println!("  {shown}{label_note} — {suggestion}");
                    }
                    if verbose {
                        println!(
                            "      candidates: {}",
                            if item.candidates.is_empty() {
                                "(none)".to_string()
                            } else {
                                item.candidates.join(", ")
                            }
                        );
                        match &matches[index] {
                            QueryOutcome::Match(matched) => {
                                println!(
                                    "      matched: {} in {} · versions {}",
                                    matched.name,
                                    matched.repos.join(", "),
                                    matched.versions.join(", ")
                                );
                                println!("      wrong match? {}", wrong_match_url(item, matched));
                            }
                            QueryOutcome::NoMatch if soar_present => {
                                println!("      full request: {}", request_url_full(item));
                            }
                            QueryOutcome::Unavailable(_) => {}
                            _ => {}
                        }
                    }
                }
                println!();
            }
        }

        // Unmanaged apt sources.
        match feed_service.unmanaged_source_names() {
            Ok(names) if names.is_empty() => println!("unmanaged apt sources: none"),
            Ok(names) => {
                println!("Unmanaged apt sources ({})", names.len());
                for name in &names {
                    println!("  {name} — see `pantry feeds audit`");
                }
            }
            Err(err) => println!("unmanaged apt sources: unavailable ({err})"),
        }
        println!();

        // Not supported: flatpak / snap — both rows are always listed so the check is visible.
        let flatpak_apps = count_flatpak_apps(&*fs, &home);
        let snap_apps = count_snap_apps(&*fs);
        let flatpak_seen = flatpak_apps > 0 || command_on_path(&*fs, &*env, "flatpak");
        let snap_seen = snap_apps > 0 || command_on_path(&*fs, &*env, "snap");
        println!("Not supported");
        if flatpak_seen {
            println!("  flatpak: {flatpak_apps} app(s) — pantry does not manage flatpak");
        } else {
            println!("  flatpak: not installed — pantry does not manage flatpak");
        }
        if snap_seen {
            println!("  snap: {snap_apps} app(s) — pantry does not manage snap");
        } else {
            println!("  snap: not installed — pantry does not manage snap");
        }
        println!();

        if !ignored.is_empty() {
            println!("Ignored by config: {}", ignored.len());
            if verbose {
                for item in &ignored {
                    println!("  {}", display(&item.path, &home));
                }
            }
            println!();
        }

        Ok(())
    }
}
