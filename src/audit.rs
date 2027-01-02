//! `pantry audit` — read-only survey of software on this machine that no channel manages.
//!
//! Scans the usual hand-install locations (AppImages, `/opt` directories, user desktop
//! entries, executable dirs), checks dpkg ownership, asks Soar's local index whether a
//! package exists, and prints a migration command or a request link. No network, no root,
//! no writes; `~/.config/pantry/config.toml` can ignore items and name desired versions.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::jsonlite::{json_items, json_string_field};
use crate::profile::Policy;

const REPO: &str = "delfin-flow/pantry";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    AppImage,
    OptDir,
    DesktopEntry,
    Executable,
}

impl Kind {
    fn group(self) -> &'static str {
        match self {
            Kind::AppImage => "AppImages",
            Kind::OptDir => "/opt",
            Kind::DesktopEntry => "Desktop entries",
            Kind::Executable => "Unmanaged executables",
        }
    }
}

#[derive(Debug, Clone)]
struct Item {
    kind: Kind,
    path: PathBuf,
    label: String,
    candidates: Vec<String>,
}

/// `pantry audit [--verbose]`.
pub fn command(args: &[String]) -> ExitCode {
    if crate::help_requested(args) {
        print!("{}", crate::HELP_AUDIT);
        return ExitCode::SUCCESS;
    }
    let mut verbose = false;
    let mut positional_only = false;
    for arg in args {
        if !positional_only && arg == "--" {
            positional_only = true;
            continue;
        }
        if !positional_only && arg == "--verbose" {
            verbose = true;
            continue;
        }
        if !positional_only && arg == "--dry-run" {
            // accepted for consistency with other commands; an audit never writes anyway
            continue;
        }
        eprintln!("error: unexpected argument '{arg}'");
        eprintln!("hint: run 'pantry audit --help'");
        eprintln!("usage: pantry audit [--verbose]");
        return ExitCode::from(2);
    }
    match run(verbose) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(1)
        }
    }
}

fn home() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or_else(|| "HOME is not set".to_string())
}

fn display(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rel) if !rel.as_os_str().is_empty() => format!("~/{}", rel.display()),
        _ => path.display().to_string(),
    }
}

fn is_appimage(path: &Path) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut head = [0u8; 11];
    if file.read_exact(&mut head).is_err() {
        return false;
    }
    &head[0..4] == b"\x7fELF" && &head[8..10] == b"AI" && matches!(head[10], 0x01 | 0x02)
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

fn dpkg_owned(paths: &[PathBuf]) -> HashSet<PathBuf> {
    if paths.is_empty() {
        return HashSet::new();
    }
    let mut cmd = Command::new("dpkg-query");
    cmd.arg("-S");
    for path in paths {
        cmd.arg(path);
    }
    let Ok(out) = cmd.output() else {
        return HashSet::new();
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut owned = HashSet::new();
    for line in stdout.lines() {
        if let Some((_, path)) = line.rsplit_once(": ") {
            owned.insert(PathBuf::from(path.trim()));
        }
    }
    owned
}

fn command_on_path(name: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| {
        let candidate = dir.join(name);
        candidate.is_file()
    })
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

fn desktop_exec(path: &Path) -> Option<(String, Option<String>)> {
    let text = fs::read_to_string(path).ok()?;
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

fn first_absolute_token(exec: &str) -> Option<String> {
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

fn serve_soar_query(
    cache: &mut HashMap<String, Option<SoarMatch>>,
    candidate: &str,
) -> Option<SoarMatch> {
    if let Some(hit) = cache.get(candidate) {
        return hit.clone();
    }
    let result = run_soar_query(candidate);
    cache.insert(candidate.to_string(), result.clone());
    result
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SoarMatch {
    name: String,
    repos: Vec<String>,
    versions: Vec<String>,
}

fn run_soar_query(candidate: &str) -> Option<SoarMatch> {
    let out = Command::new("soar")
        .args(["query", candidate, "-j"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let items = json_items(&text)?;
    let mut repos: Vec<String> = Vec::new();
    let mut versions: Vec<String> = Vec::new();
    let mut name: Option<String> = None;
    for item in items {
        let Some(item_name) = json_string_field(&item, "name") else {
            continue;
        };
        if !item_name.eq_ignore_ascii_case(candidate) {
            continue;
        }
        name = Some(item_name);
        if let Some(repo) = json_string_field(&item, "repo") {
            if !repos.contains(&repo) {
                repos.push(repo);
            }
        }
        if let Some(version) = json_string_field(&item, "version") {
            if !versions.contains(&version) {
                versions.push(version);
            }
        }
    }
    let name = name?;
    Some(SoarMatch {
        name,
        repos,
        versions,
    })
}

fn percent_encode(value: &str) -> String {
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

fn issue_url(template: &str, title: &str, body: &str) -> String {
    format!(
        "https://github.com/{REPO}/issues/new?template={template}&title={}&body={}",
        percent_encode(title),
        percent_encode(body)
    )
}

fn request_title(item: &Item) -> String {
    format!("package request: {}", item.label)
}

fn request_body(item: &Item) -> String {
    format!(
        "App: {}\nDetected path: {}\nKind: {}\nCandidates tried: {}\n",
        item.label,
        item.path.display(),
        item.kind.group(),
        item.candidates.join(", ")
    )
}

/// The compact request link printed on the item line (title only; the form asks the rest).
fn request_url(item: &Item) -> String {
    format!(
        "https://github.com/{REPO}/issues/new?template=package-request.yml&title={}",
        percent_encode(&request_title(item))
    )
}

/// The full link (with the detection details in the body), printed under `--verbose`.
fn request_url_full(item: &Item) -> String {
    issue_url(
        "package-request.yml",
        &request_title(item),
        &request_body(item),
    )
}

fn wrong_match_url(item: &Item, matched: &SoarMatch) -> String {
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
fn exec_candidate(path: &Path, home: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
    let base = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if base == "pantry" || base == "soar" {
        return None;
    }
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if resolved
        .to_string_lossy()
        .starts_with(&home.join(".local/share/soar").display().to_string())
    {
        return None;
    }
    if !is_executable(&resolved) {
        return None;
    }
    Some((path.to_path_buf(), (resolved != path).then_some(resolved)))
}

fn run(verbose: bool) -> Result<(), String> {
    let home = home()?;
    let config = crate::config::load()
        .map_err(|err| format!("{err}\nhint: run 'pantry config test' or 'pantry config fresh'"))?;
    let policy = crate::profile::effective(&config).map_err(|err| {
        format!("{err}\nhint: run 'pantry profile list' or 'pantry profile test <id>'")
    })?;

    let mut items = Vec::new();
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
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_named = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().ends_with(".appimage"));
            if is_named || is_appimage(&path) {
                items.push(appimage_item(path));
            }
        }
    }

    // /opt directories not owned by dpkg.
    if let Ok(entries) = fs::read_dir("/opt") {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                opt_candidates.push(path);
            }
        }
    }
    owned_paths.extend(opt_candidates.iter().cloned());

    // User desktop entries whose command is an absolute path outside dpkg/soar.
    let apps_dir = home.join(".local/share/applications");
    if let Ok(entries) = fs::read_dir(&apps_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some((name, Some(command))) = desktop_exec(&path) else {
                continue;
            };
            let target = PathBuf::from(&command);
            if !target.exists()
                || command.starts_with(&home.join(".local/share/soar").display().to_string())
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
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if let Some((candidate, resolved)) = exec_candidate(&path, &home) {
                exec_candidates.push(candidate);
                if let Some(resolved) = resolved {
                    owned_paths.push(resolved);
                }
            }
        }
    }

    // Extra scan locations from host config `[audit] paths` (~ expands to $HOME).
    for entry in &config.scan_paths {
        let Some(dir) = crate::config::expand_home(entry) else {
            continue;
        };
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_named = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().ends_with(".appimage"));
            if is_named || is_appimage(&path) {
                items.push(appimage_item(path));
            } else if let Some((candidate, resolved)) = exec_candidate(&path, &home) {
                exec_candidates.push(candidate);
                if let Some(resolved) = resolved {
                    owned_paths.push(resolved);
                }
            }
        }
    }
    owned_paths.extend(exec_candidates.iter().cloned());

    let owned = dpkg_owned(&owned_paths);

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
        let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        if owned.contains(&resolved) {
            continue;
        }
        if opt_reported
            .iter()
            .filter(|p| p.is_dir() || p.display().to_string().starts_with("/opt/"))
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

    // Config ignore filter.
    let mut ignored: Vec<&Item> = Vec::new();
    let mut kept: Vec<Item> = Vec::new();
    for item in &items {
        if policy.is_ignored(&item.path, &item.label) {
            ignored.push(item);
        } else {
            kept.push(item.clone());
        }
    }
    let mut items = kept;
    items.sort_by(|a, b| (a.kind, &a.path).cmp(&(b.kind, &b.path)));

    let soar_present = command_on_path("soar");
    let mut cache: HashMap<String, Option<SoarMatch>> = HashMap::new();
    let mut matches: Vec<Option<SoarMatch>> = Vec::with_capacity(items.len());
    for item in &items {
        let mut found = None;
        if soar_present {
            for candidate in &item.candidates {
                if let Some(hit) = serve_soar_query(&mut cache, candidate) {
                    found = Some(hit);
                    break;
                }
            }
        }
        matches.push(found);
    }

    // ---- report ----
    println!("pantry audit — software not managed by apt, Soar or pantry feeds");
    println!();
    for id in &policy.missing {
        println!("profile: active profile '{id}' not found — run 'pantry profile list'");
    }
    if !policy.missing.is_empty() {
        println!();
    }
    if !policy.pins.is_empty() {
        println!("Pinned versions ({})", policy.pins.len());
        for status in crate::profile::evaluate(&policy.pins, &policy) {
            println!("  {}", crate::profile::plan_line(&status));
        }
        for line in crate::profile::override_lines(&policy.overrides) {
            println!("  note: {line}");
        }
        for line in crate::profile::channel_override_lines(&policy.channel_overrides) {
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
                    || item.path.file_name().and_then(|n| n.to_str()) == Some(item.label.as_str())
                {
                    String::new()
                } else {
                    format!(" ({})", item.label)
                };
                let suggestion =
                    suggestion_for(item, matches[index].as_ref(), &policy, soar_present);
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
                    if let Some(matched) = &matches[index] {
                        println!(
                            "      matched: {} in {} · versions {}",
                            matched.name,
                            matched.repos.join(", "),
                            matched.versions.join(", ")
                        );
                        println!("      wrong match? {}", wrong_match_url(item, matched));
                    } else if soar_present {
                        println!("      full request: {}", request_url_full(item));
                    }
                }
            }
            println!();
        }
    }

    // Unmanaged apt sources.
    match crate::feeds::unmanaged_source_names() {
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
    let flatpak_apps = count_flatpak_apps(&home);
    let snap_apps = count_snap_apps();
    let flatpak_seen = flatpak_apps > 0 || command_on_path("flatpak");
    let snap_seen = snap_apps > 0 || command_on_path("snap");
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

fn suggestion_for(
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

fn count_flatpak_apps(home: &Path) -> usize {
    let mut count = 0;
    for dir in [
        home.join(".local/share/flatpak/app"),
        PathBuf::from("/var/lib/flatpak/app"),
    ] {
        if let Ok(entries) = fs::read_dir(dir) {
            count += entries.flatten().filter(|e| e.path().is_dir()).count();
        }
    }
    count
}

fn count_snap_apps() -> usize {
    let Ok(entries) = fs::read_dir("/var/lib/snapd/snaps") else {
        return 0;
    };
    let mut names: HashSet<String> = HashSet::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(stem) = name.strip_suffix(".snap") {
            let base = stem.rsplit_once('_').map(|(base, _)| base).unwrap_or(stem);
            names.insert(base.to_string());
        }
    }
    names.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jsonlite::{json_items, json_string_field};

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
        let dir = std::env::temp_dir().join(format!("pantry-audit-magic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let mut type2 = b"\x7fELF\x02\x01\x01\x00".to_vec();
        type2.extend_from_slice(b"AI\x02");
        assert!(is_appimage(&write("type2.AppImage", &type2)));
        let mut type1 = b"\x7fELF\x02\x01\x01\x00".to_vec();
        type1.extend_from_slice(b"AI\x01");
        assert!(is_appimage(&write("type1.AppImage", &type1)));
        assert!(!is_appimage(&write("plain", b"just text, not an elf")));
        let mut elf_only = b"\x7fELF\x02\x01\x01\x00".to_vec();
        elf_only.extend_from_slice(b"no magic");
        assert!(!is_appimage(&write("elf", &elf_only)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_soar_query_json_items() {
        let text = r#"{"items":[{"name":"ventoy","family":null,"repo":"pantry","version":"1.1.19"},{"name":"ventoy","repo":"soarpkgs","version":"1.1.19-1"}],"total":2}"#;
        let items = json_items(text).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(
            json_string_field(&items[0], "name").as_deref(),
            Some("ventoy")
        );
        assert_eq!(
            json_string_field(&items[0], "repo").as_deref(),
            Some("pantry")
        );
        assert_eq!(
            json_string_field(&items[1], "version").as_deref(),
            Some("1.1.19-1")
        );

        let empty = r#"{"items":[],"total":0}"#;
        assert!(json_items(empty).unwrap().is_empty());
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
    }
}
