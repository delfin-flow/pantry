//! Feeds component: the declarative third-party apt feed registry over the filesystem,
//! environment and process contracts. `audit` is read-only; `apply`/`remove` write only
//! pantry's own two files (scoped, backed up, revertible).

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::components::{env, fs};
use crate::contracts::env::Environment;
use crate::contracts::filesystem::FileSystem;
use crate::contracts::services::FeedService;
use crate::domain::feed::{
    self, basename, join_unique, managed_key_path, managed_paths, managed_sources_path,
    normalize_uri, parse_deb822, parse_one_line, render_sources, stanzas_for_feed, unmanaged_files,
    unmanaged_source_basenames, FeedDef, SourceStanza,
};
use crate::domain::pgp;
use crate::registry::Registry;

const APT_SOURCES_DIR: &str = "/etc/apt/sources.list.d";
const APT_SOURCES_LIST: &str = "/etc/apt/sources.list";
const APT_TRUSTED_KEYRING: &str = "/etc/apt/trusted.gpg";
const APT_TRUSTED_KEYRING_DIR: &str = "/etc/apt/trusted.gpg.d";
const PANTRY_KEYRING_DIR: &str = "/etc/apt/keyrings";

type FeedFacades = (Arc<dyn FileSystem>, Arc<dyn Environment>);

pub struct FeedComponent {
    registry: Arc<Registry>,
}

impl FeedComponent {
    pub fn new(registry: Arc<Registry>) -> Self {
        Self { registry }
    }

    fn facades(&self) -> Result<FeedFacades, String> {
        Ok((fs(&self.registry)?, env(&self.registry)?))
    }
}

// ---------------------------------------------------------------------------
// Feed definition loading
// ---------------------------------------------------------------------------

fn discover_feeds_dir(fs: &dyn FileSystem, env: &dyn Environment) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(cwd) = env.current_dir() {
        for ancestor in cwd.ancestors() {
            candidates.push(ancestor.join("feeds"));
        }
    }
    if let Some(exe) = env.current_exe() {
        if let Some(dir) = exe.parent() {
            for ancestor in dir.ancestors().take(5) {
                candidates.push(ancestor.join("feeds"));
            }
        }
    }
    candidates
        .into_iter()
        .find(|dir| fs.is_dir(dir) && dir_has_toml(fs, dir))
}

fn dir_has_toml(fs: &dyn FileSystem, dir: &Path) -> bool {
    fs.read_dir(dir).is_ok_and(|entries| {
        entries
            .iter()
            .any(|path| path.extension().and_then(|e| e.to_str()) == Some("toml"))
    })
}

fn load_dir(fs: &dyn FileSystem, dir: &Path) -> Result<Vec<FeedDef>, String> {
    let entries = fs
        .read_dir(dir)
        .map_err(|err| format!("cannot read feed definitions in {}: {err}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .into_iter()
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("toml"))
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err(format!("no feeds/*.toml definitions in {}", dir.display()));
    }

    let mut defs = Vec::new();
    for path in paths {
        let text = fs
            .read_to_string(&path)
            .map_err(|err| format!("{}: {err}", path.display()))?;
        let def = FeedDef::parse(&text).map_err(|err| format!("{}: {err}", path.display()))?;
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
            if stem != def.id {
                return Err(format!(
                    "{}: id '{}' does not match filename stem '{stem}'",
                    path.display(),
                    def.id
                ));
            }
        }
        if defs.iter().any(|existing: &FeedDef| existing.id == def.id) {
            return Err(format!(
                "{}: duplicate feed id '{}'",
                path.display(),
                def.id
            ));
        }
        defs.push(def);
    }
    defs.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(defs)
}

fn load_definitions_with(
    fs: &dyn FileSystem,
    env: &dyn Environment,
) -> Result<Vec<FeedDef>, String> {
    if let Some(dir) = env.var("PANTRY_FEEDS_DIR") {
        if !dir.trim().is_empty() {
            return load_dir(fs, Path::new(&dir));
        }
    }
    if let Some(dir) = discover_feeds_dir(fs, env) {
        return load_dir(fs, &dir);
    }
    feed::embedded_feeds()
}

// ---------------------------------------------------------------------------
// Apt sources (read-only)
// ---------------------------------------------------------------------------

fn scan_sources(fs: &dyn FileSystem, dir: &Path) -> Vec<SourceStanza> {
    let Ok(entries) = fs.read_dir(dir) else {
        return Vec::new();
    };
    let mut paths = entries;
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let is_sources = name.ends_with(".sources");
        let is_list = name.ends_with(".list");
        if !is_sources && !is_list {
            continue;
        }
        let Ok(content) = fs.read_to_string(&path) else {
            continue;
        };
        let label = path.display().to_string();
        if is_sources {
            out.extend(parse_deb822(&content, &label));
        } else {
            out.extend(parse_one_line(&content, &label));
        }
    }
    out
}

/// All source stanzas currently configured on the host: every file in
/// `/etc/apt/sources.list.d/` plus `/etc/apt/sources.list`.
fn current_source_stanzas(fs: &dyn FileSystem) -> Vec<SourceStanza> {
    let mut stanzas = scan_sources(fs, Path::new(APT_SOURCES_DIR));
    if let Ok(content) = fs.read_to_string(Path::new(APT_SOURCES_LIST)) {
        stanzas.extend(parse_one_line(&content, APT_SOURCES_LIST));
    }
    stanzas
}

fn trusted_keyring_paths(fs: &dyn FileSystem) -> Vec<String> {
    let mut paths = Vec::new();
    if fs.is_file(Path::new(APT_TRUSTED_KEYRING)) {
        paths.push(APT_TRUSTED_KEYRING.to_string());
    }
    if let Ok(entries) = fs.read_dir(Path::new(APT_TRUSTED_KEYRING_DIR)) {
        let mut files: Vec<PathBuf> = entries
            .into_iter()
            .filter(|path| {
                fs.is_file(path)
                    && matches!(
                        path.extension().and_then(|ext| ext.to_str()),
                        Some("gpg") | Some("asc")
                    )
            })
            .collect();
        files.sort();
        paths.extend(files.into_iter().map(|path| path.display().to_string()));
    }
    paths
}

/// Existing sources whose URI matches a declared feed but whose file is not
/// `pantry-<id>.sources` (e.g. Docker's vendor-configured `docker.sources`).
fn unmanaged_conflicts(feed: &FeedDef, stanzas: &[SourceStanza]) -> Vec<SourceStanza> {
    let pantry_name = format!("pantry-{}.sources", feed.id);
    let feed_uri = normalize_uri(&feed.uri);
    stanzas
        .iter()
        .filter(|stanza| {
            let same_uri = stanza.uris.iter().any(|uri| normalize_uri(uri) == feed_uri);
            let managed_name = Path::new(&stanza.file)
                .file_name()
                .and_then(|name| name.to_str())
                .map(|name| name == pantry_name)
                .unwrap_or(false);
            same_uri && !managed_name
        })
        .cloned()
        .collect()
}

/// Ready-to-run removal command for each unmanaged conflict blocking `feeds apply`.
fn conflict_removal_lines(
    feed: &FeedDef,
    conflicts: &[SourceStanza],
    all: &[SourceStanza],
    trusted_keyrings: &[String],
    read_key: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Vec<String> {
    conflicts
        .iter()
        .map(|conflict| {
            if conflict.file == APT_SOURCES_LIST {
                return format!(
                    "  edit {} — remove the matching '{}' line",
                    shell_quote(&conflict.file),
                    normalize_uri(&feed.uri)
                );
            }
            let mut parts: Vec<String> = vec![shell_quote(&conflict.file)];
            if conflict.signed_by.is_empty() {
                for path in trusted_keyrings {
                    if path == APT_TRUSTED_KEYRING {
                        continue;
                    }
                    let Some(bytes) = read_key(path) else {
                        continue;
                    };
                    let Ok(found) = pgp::fingerprints(&bytes) else {
                        continue;
                    };
                    let all_ours = !found.is_empty()
                        && found.iter().all(|fingerprint| {
                            feed.fingerprints
                                .iter()
                                .any(|declared| declared.eq_ignore_ascii_case(fingerprint))
                        });
                    let quoted = shell_quote(path);
                    if all_ours && !parts.contains(&quoted) {
                        parts.push(quoted);
                    }
                }
            } else {
                for key in &conflict.signed_by {
                    let shared = all.iter().any(|stanza| {
                        stanza.file != conflict.file && stanza.signed_by.contains(key)
                    });
                    let quoted = shell_quote(key);
                    if !shared && !parts.contains(&quoted) {
                        parts.push(quoted);
                    }
                }
            }
            format!("  sudo rm -f {}", parts.join(" "))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Write path: apply / remove (scoped, backed up, revertible)
// ---------------------------------------------------------------------------

fn default_backup_root(stamp: u64) -> PathBuf {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    PathBuf::from(format!(
        "/var/backups/pantry/feeds-{stamp}-{}-{sequence}",
        std::process::id()
    ))
}

fn backup_root(env: &dyn Environment) -> PathBuf {
    if let Some(dir) = env.var("PANTRY_BACKUP_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    default_backup_root(env.now_unix_secs())
}

#[derive(Debug, Default)]
pub struct Backups {
    pub root: Option<PathBuf>,
    pub entries: Vec<(PathBuf, PathBuf)>,
}

impl Backups {
    fn empty() -> Self {
        Self::default()
    }
}

fn backup_files(fs: &dyn FileSystem, paths: &[PathBuf], root: &Path) -> Result<Backups, String> {
    let mut entries = Vec::new();
    for original in paths {
        if !fs.exists(original) {
            continue;
        }
        let relative = original.strip_prefix("/").unwrap_or(original.as_path());
        let destination = root.join(relative);
        if let Some(parent) = destination.parent() {
            fs.create_dir_all(parent)
                .map_err(|err| format!("cannot create backup dir {}: {err}", parent.display()))?;
        }
        fs.copy(original, &destination).map_err(|err| {
            format!(
                "cannot back up {} to {}: {err}",
                original.display(),
                destination.display()
            )
        })?;
        entries.push((original.clone(), destination));
    }
    if entries.is_empty() {
        return Ok(Backups::empty());
    }
    let mut manifest = String::from("# pantry feeds backup manifest\n# original\tbackup\n");
    for (original, destination) in &entries {
        manifest.push_str(&format!(
            "{}\t{}\n",
            original.display(),
            destination.display()
        ));
    }
    let manifest_path = root.join("MANIFEST.txt");
    fs.write(&manifest_path, manifest.as_bytes())
        .map_err(|err| format!("cannot write {}: {err}", manifest_path.display()))?;
    Ok(Backups {
        root: Some(root.to_path_buf()),
        entries,
    })
}

fn managed_write_error(path: &Path, err: &std::io::Error) -> String {
    if err.kind() == std::io::ErrorKind::PermissionDenied {
        format!(
            "cannot write {}: permission denied (pantry feeds apply needs root; run it with sudo)",
            path.display()
        )
    } else {
        format!("cannot write {}: {err}", path.display())
    }
}

fn managed_temp_path(path: &Path) -> PathBuf {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let mut name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("pantry"));
    name.push(format!(".tmp-{}-{sequence}", std::process::id()));
    path.with_file_name(name)
}

/// Write `content` to a temp file next to `path` (0644 on unix) and return the
/// temp path ready to be renamed into place. Cleans the temp file on failure.
fn stage_managed(fs: &dyn FileSystem, path: &Path, content: &str) -> Result<PathBuf, String> {
    if let Some(parent) = path.parent() {
        fs.create_dir_all(parent)
            .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
    }
    let temp = managed_temp_path(path);
    if let Err(err) = fs.write_new(&temp, content.as_bytes(), 0o644) {
        let _ = fs.remove_file(&temp);
        return Err(managed_write_error(path, &err));
    }
    Ok(temp)
}

/// Atomically replace one file via temp + rename in the same directory.
fn write_managed(fs: &dyn FileSystem, path: &Path, content: &str) -> Result<(), String> {
    let temp = stage_managed(fs, path, content)?;
    if let Err(err) = fs.rename(&temp, path) {
        let _ = fs.remove_file(&temp);
        return Err(managed_write_error(path, &err));
    }
    Ok(())
}

fn restore_previous(
    fs: &dyn FileSystem,
    target: &Path,
    saved: Option<&Path>,
) -> Result<(), String> {
    match saved {
        Some(saved) => {
            let content = fs
                .read_to_string(saved)
                .map_err(|err| format!("cannot read backup {}: {err}", saved.display()))?;
            write_managed(fs, target, &content)
        }
        None => match fs.remove_file(target) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("cannot remove {}: {err}", target.display())),
        },
    }
}

/// Stage both managed files, then rename both into place. If a rename fails the
/// already-installed file is rolled back to its previous content (or removed
/// when it did not exist before), and the error says so plus where the backup is.
fn write_managed_pair_with<R>(
    fs: &dyn FileSystem,
    sources: (&Path, &str),
    key: (&Path, &str),
    backup_root: &Path,
    mut rename: R,
) -> Result<Backups, String>
where
    R: FnMut(&Path, &Path) -> std::io::Result<()>,
{
    let (sources_path, sources_content) = sources;
    let (key_path, key_content) = key;
    let paths = [sources_path.to_path_buf(), key_path.to_path_buf()];
    let backups = backup_files(fs, &paths, backup_root)?;
    let backup_hint = backups
        .root
        .as_ref()
        .map(|root| format!("backup manifest: {}/MANIFEST.txt", root.display()))
        .unwrap_or_else(|| "no previous files existed to back up".into());

    let key_temp = match stage_managed(fs, key_path, key_content) {
        Ok(temp) => temp,
        Err(err) => return Err(format!("{err}; no files were changed ({backup_hint})")),
    };
    let sources_temp = match stage_managed(fs, sources_path, sources_content) {
        Ok(temp) => temp,
        Err(err) => {
            let _ = fs.remove_file(&key_temp);
            return Err(format!("{err}; no files were changed ({backup_hint})"));
        }
    };

    if let Err(err) = rename(&key_temp, key_path) {
        let _ = fs.remove_file(&key_temp);
        let _ = fs.remove_file(&sources_temp);
        return Err(format!(
            "{}; no files were changed ({backup_hint})",
            managed_write_error(key_path, &err)
        ));
    }
    if let Err(err) = rename(&sources_temp, sources_path) {
        let _ = fs.remove_file(&sources_temp);
        let saved_key = backups
            .entries
            .iter()
            .find(|(original, _)| original == key_path)
            .map(|(_, saved)| saved.as_path());
        let outcome = match restore_previous(fs, key_path, saved_key) {
            Ok(()) => format!("previous state restored ({backup_hint})"),
            Err(restore_err) => format!(
                "restore of {} failed: {restore_err}; restore manually from {backup_hint}",
                key_path.display()
            ),
        };
        return Err(format!(
            "{}; {outcome}",
            managed_write_error(sources_path, &err)
        ));
    }
    Ok(backups)
}

fn write_managed_pair(
    fs: &dyn FileSystem,
    sources: (&Path, &str),
    key: (&Path, &str),
    backup_root: &Path,
) -> Result<Backups, String> {
    write_managed_pair_with(fs, sources, key, backup_root, |from, to| {
        fs.rename(from, to)
    })
}

fn shell_quote(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('\'');
    for ch in value.chars() {
        if ch == '\'' {
            quoted.push_str("'\\''");
        } else {
            quoted.push(ch);
        }
    }
    quoted.push('\'');
    quoted
}

fn revert_remove_command(backups: &Backups) -> String {
    if backups.entries.is_empty() {
        return "nothing to restore".into();
    }
    backups
        .entries
        .iter()
        .map(|(original, saved)| {
            let parent = original
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "/".into());
            format!(
                "sudo mkdir -p {} && sudo cp {} {}",
                shell_quote(&parent),
                shell_quote(&saved.display().to_string()),
                shell_quote(&original.display().to_string())
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

#[derive(Debug)]
pub struct RemoveOutcome {
    pub targets: Vec<PathBuf>,
    pub existed: Vec<PathBuf>,
    pub removed: Vec<PathBuf>,
    pub backups: Backups,
}

/// Delete only `pantry-<id>.sources` and `pantry-<id>.asc` under the given
/// directories (backing up any that exist first). Never touches other files.
/// A later removal failure restores the files already removed from the backup
/// (AR-36) and says so in the error.
fn remove_managed_with<F>(
    fs: &dyn FileSystem,
    sources_dir: &Path,
    keyring_dir: &Path,
    id: &str,
    dry_run: bool,
    backup_root: &Path,
    mut remove: F,
) -> Result<RemoveOutcome, String>
where
    F: FnMut(&Path) -> std::io::Result<()>,
{
    let targets = managed_paths(sources_dir, keyring_dir, id).to_vec();
    let existed: Vec<PathBuf> = targets
        .iter()
        .filter(|path| fs.exists(path))
        .cloned()
        .collect();
    if dry_run || existed.is_empty() {
        return Ok(RemoveOutcome {
            targets,
            existed,
            removed: Vec::new(),
            backups: Backups::empty(),
        });
    }
    let backups = backup_files(fs, &existed, backup_root)?;
    let hint = backups
        .root
        .as_ref()
        .map(|r| format!("{}/MANIFEST.txt", r.display()))
        .unwrap_or_default();
    let mut removed = Vec::new();
    for path in &existed {
        match remove(path) {
            Ok(()) => removed.push(path.clone()),
            Err(err) => {
                let mut restore_failures = Vec::new();
                for done in &removed {
                    let saved = backups
                        .entries
                        .iter()
                        .find(|(original, _)| original == done)
                        .map(|(_, saved)| saved.as_path());
                    if let Some(saved) = saved {
                        if let Err(restore_err) = fs.copy(saved, done) {
                            restore_failures.push(format!("{}: {restore_err}", done.display()));
                        }
                    }
                }
                let outcome = if restore_failures.is_empty() {
                    format!("already-removed files restored from the backup ({hint})")
                } else {
                    format!(
                        "restore failed for {}; restore manually from {hint}",
                        restore_failures.join(", ")
                    )
                };
                return Err(format!(
                    "cannot remove {}: {err} ({outcome})",
                    path.display()
                ));
            }
        }
    }
    Ok(RemoveOutcome {
        targets,
        existed,
        removed,
        backups,
    })
}

fn remove_managed(
    fs: &dyn FileSystem,
    sources_dir: &Path,
    keyring_dir: &Path,
    id: &str,
    dry_run: bool,
    backup_root: &Path,
) -> Result<RemoveOutcome, String> {
    remove_managed_with(
        fs,
        sources_dir,
        keyring_dir,
        id,
        dry_run,
        backup_root,
        |path| fs.remove_file(path),
    )
}

// ---------------------------------------------------------------------------
// Audit report and health warnings
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyStatus {
    Matches,
    Mismatch,
    Absent,
}

impl KeyStatus {
    fn as_str(self) -> &'static str {
        match self {
            KeyStatus::Matches => "key-matches",
            KeyStatus::Mismatch => "key-mismatch",
            KeyStatus::Absent => "key-absent",
        }
    }
}

fn key_status_for(
    feed: &FeedDef,
    matching: &[&SourceStanza],
    trusted_keyrings: &[String],
    read_key: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> (KeyStatus, Vec<String>) {
    let mut candidates: Vec<String> = Vec::new();
    for stanza in matching {
        // A source without Signed-By is authenticated by apt against the global
        // trusted keyring (trusted.gpg + trusted.gpg.d/*), just like apt itself.
        let paths: Vec<String> = if stanza.signed_by.is_empty() {
            trusted_keyrings.to_vec()
        } else {
            stanza.signed_by.clone()
        };
        for path in paths {
            if !candidates.contains(&path) {
                candidates.push(path);
            }
        }
    }
    let pantry_key = format!("{PANTRY_KEYRING_DIR}/pantry-{}.asc", feed.id);
    if !candidates.contains(&pantry_key) {
        candidates.push(pantry_key);
    }

    let mut existing = Vec::new();
    let mut matching_paths = Vec::new();
    let mut found_any_fingerprints = false;
    let mut matches = false;
    for path in &candidates {
        let Some(bytes) = read_key(path) else {
            continue;
        };
        existing.push(path.clone());
        if let Ok(found) = pgp::fingerprints(&bytes) {
            if !found.is_empty() {
                found_any_fingerprints = true;
            }
            if found.iter().any(|fingerprint| {
                feed.fingerprints
                    .iter()
                    .any(|declared| declared.eq_ignore_ascii_case(fingerprint))
            }) {
                matches = true;
                if !matching_paths.contains(path) {
                    matching_paths.push(path.clone());
                }
            }
        }
    }

    let status = if matches {
        KeyStatus::Matches
    } else if found_any_fingerprints {
        KeyStatus::Mismatch
    } else {
        KeyStatus::Absent
    };
    let paths = if matches { matching_paths } else { existing };
    (status, paths)
}

/// An unmanaged source that carries the same key as a declared feed is a duplicate of it
/// (the vendor's own apt file next to pantry's, e.g. after a vendor `.deb` install).
/// Returns `(feed id, source path, key paths to remove)` when that is the case.
fn unmanaged_duplicate(
    file: &str,
    stanzas: &[&SourceStanza],
    feeds: &[FeedDef],
    trusted_keyrings: &[String],
    read_key: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<(String, String, Vec<String>)> {
    let mut key_paths: Vec<String> = Vec::new();
    let mut explicit = false;
    for stanza in stanzas {
        let paths: &[String] = if stanza.signed_by.is_empty() {
            trusted_keyrings
        } else {
            explicit = true;
            &stanza.signed_by
        };
        for path in paths {
            if !key_paths.contains(path) {
                key_paths.push(path.clone());
            }
        }
    }
    let mut found_feed: Option<String> = None;
    'feeds: for feed in feeds {
        for path in &key_paths {
            let Some(bytes) = read_key(path) else {
                continue;
            };
            let Ok(found) = pgp::fingerprints(&bytes) else {
                continue;
            };
            if found.iter().any(|fingerprint| {
                feed.fingerprints
                    .iter()
                    .any(|declared| declared.eq_ignore_ascii_case(fingerprint))
            }) {
                found_feed = Some(feed.id.clone());
                break 'feeds;
            }
        }
    }
    let feed_id = found_feed?;
    // Only remove keys the source itself names (Signed-By); a key in the global trusted
    // keyring may be shared — then only the source file is removed.
    let rm_keys: Vec<String> = if explicit {
        key_paths
            .iter()
            .filter(|path| read_key(path).is_some())
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    Some((feed_id, file.to_string(), rm_keys))
}

fn build_report(
    feeds: &[FeedDef],
    stanzas: &[SourceStanza],
    trusted_keyrings: &[String],
    read_key: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> String {
    let mut out = String::new();
    if feeds.is_empty() {
        out.push_str("(no feed definitions)\n");
    }

    let id_width = feeds.iter().map(|feed| feed.id.len()).max().unwrap_or(0);
    for feed in feeds {
        let matching = stanzas_for_feed(feed, stanzas);
        let managed_name = format!("pantry-{}.sources", feed.id);
        let managed = matching
            .iter()
            .any(|stanza| basename(&stanza.file) == managed_name);
        let mut other_files: Vec<String> = Vec::new();
        for stanza in &matching {
            let name = basename(&stanza.file);
            if name != managed_name && !other_files.contains(&name) {
                other_files.push(name);
            }
        }

        let (key_status, _key_paths) = key_status_for(feed, &matching, trusted_keyrings, read_key);

        // State = who owns the active source file: pantry's managed file, a vendor
        // file, or nothing. The definition itself lives in `feeds/<id>.toml`.
        let state = if matching.is_empty() {
            "absent"
        } else if managed {
            "pantry"
        } else {
            "vendor"
        };
        let owner = match state {
            "absent" => "—".to_string(),
            "pantry" => managed_name.clone(),
            _ => other_files.join(", "),
        };

        let mut notes: Vec<String> = Vec::new();
        if state != "absent" {
            if key_status.as_str() != "key-matches" {
                notes.push(key_status.as_str().into());
            }
            if !matching.iter().any(|stanza| stanza.enabled) {
                notes.push("disabled".into());
            }
        }
        if managed && !other_files.is_empty() {
            notes.push(format!("duplicate: {}", other_files.join(", ")));
        }
        if feed.paid {
            notes.push("paid (gated)".into());
        }

        out.push_str(&format!("{:<id_width$}  {:<6}  {}", feed.id, state, owner));
        if !notes.is_empty() {
            out.push_str(&format!(" — {}", notes.join(", ")));
        }
        out.push('\n');
    }

    // The shared classification: every file covered by a declared feed, or unmanaged.
    let unmanaged = unmanaged_files(feeds, stanzas);
    out.push('\n');
    if unmanaged.is_empty() {
        out.push_str("unmanaged sources: none\n");
    } else {
        out.push_str(&format!("unmanaged sources ({}):\n", unmanaged.len()));
        for view in &unmanaged {
            out.push_str(&format!(
                "  {} — {}\n",
                view.basename,
                join_unique(&view.uris)
            ));
            let file_stanzas: Vec<&SourceStanza> = stanzas
                .iter()
                .filter(|stanza| stanza.file == view.file)
                .collect();
            if let Some((feed_id, source_path, key_paths)) =
                unmanaged_duplicate(&view.file, &file_stanzas, feeds, trusted_keyrings, read_key)
            {
                out.push_str(&format!(
                    "    duplicate of declared feed '{feed_id}' (same key) — remove the vendor copy:\n    sudo rm -f {}{}\n",
                    source_path,
                    if key_paths.is_empty() {
                        String::new()
                    } else {
                        format!(" {}", key_paths.join(" "))
                    }
                ));
            }
        }
    }
    out
}

fn build_health_warnings(
    feeds: &[FeedDef],
    stanzas: &[SourceStanza],
    trusted_keyrings: &[String],
    read_key: &dyn Fn(&str) -> Option<Vec<u8>>,
    sources_dir: &Path,
    keyring_dir: &Path,
) -> Vec<String> {
    let mut warnings = Vec::new();

    // Vendor duplicates: unmanaged files carrying a declared feed's key.
    for view in unmanaged_files(feeds, stanzas) {
        let file_stanzas: Vec<&SourceStanza> = stanzas
            .iter()
            .filter(|stanza| stanza.file == view.file)
            .collect();
        if let Some((feed_id, source_path, _key_paths)) =
            unmanaged_duplicate(&view.file, &file_stanzas, feeds, trusted_keyrings, read_key)
        {
            warnings.push(format!(
                "  {feed_id} — {} (duplicate)",
                basename(&source_path)
            ));
        }
    }

    for feed in feeds {
        let pantry_src = managed_sources_path(sources_dir, &feed.id);
        let pantry_key = managed_key_path(keyring_dir, &feed.id);
        let present_files: Vec<String> = stanzas_for_feed(feed, stanzas)
            .iter()
            .map(|stanza| basename(&stanza.file))
            .collect();
        let mut present_files: Vec<String> = present_files;
        present_files.dedup();
        if pantry_src.exists() {
            let key_ok = read_key(&pantry_key.display().to_string())
                .and_then(|bytes| pgp::fingerprints(&bytes).ok())
                .map(|fps| {
                    fps.iter().any(|fp| {
                        feed.fingerprints
                            .iter()
                            .any(|declared| declared.eq_ignore_ascii_case(fp))
                    })
                })
                .unwrap_or(false);
            if !key_ok {
                warnings.push(format!(
                    "  {} — pantry cannot manage (key missing or mismatch)",
                    feed.id
                ));
            }
        } else if !present_files.is_empty() {
            warnings.push(format!("  {} — {}", feed.id, present_files.join(", ")));
        }
    }
    warnings
}

impl FeedService for FeedComponent {
    fn load_definitions(&self) -> Result<Vec<FeedDef>, String> {
        let (fs, env) = self.facades()?;
        load_definitions_with(&*fs, &*env)
    }

    fn audit_report(&self) -> Result<String, String> {
        let (fs, env) = self.facades()?;
        let feeds = load_definitions_with(&*fs, &*env)?;
        let stanzas = current_source_stanzas(&*fs);
        let trusted_keyrings = trusted_keyring_paths(&*fs);
        Ok(build_report(&feeds, &stanzas, &trusted_keyrings, &|path| {
            fs.read(Path::new(path)).ok()
        }))
    }

    fn health_warnings(&self) -> Vec<String> {
        let resolved = (fs(&self.registry), env(&self.registry));
        let (Ok(fs), Ok(env)) = resolved else {
            return vec!["feeds: capability unavailable".to_string()];
        };
        let feeds = match load_definitions_with(&*fs, &*env) {
            Ok(feeds) => feeds,
            Err(err) => return vec![format!("feeds: definitions unavailable: {err}")],
        };
        let stanzas = current_source_stanzas(&*fs);
        let trusted_keyrings = trusted_keyring_paths(&*fs);
        build_health_warnings(
            &feeds,
            &stanzas,
            &trusted_keyrings,
            &|path| fs.read(Path::new(path)).ok(),
            Path::new(APT_SOURCES_DIR),
            Path::new(PANTRY_KEYRING_DIR),
        )
    }

    fn unmanaged_source_names(&self) -> Result<Vec<String>, String> {
        let (fs, env) = self.facades()?;
        let feeds = load_definitions_with(&*fs, &*env)?;
        let stanzas = current_source_stanzas(&*fs);
        Ok(unmanaged_source_basenames(&feeds, &stanzas))
    }

    fn apply(&self, id: &str, dry_run: bool, allow_paid: bool) -> ExitCode {
        if !feed::valid_feed_id(id) {
            eprintln!("error: invalid feed id '{id}'");
            eprintln!("hint: use letters, digits, '-' or '_'");
            eprintln!("usage: pantry feeds apply <id> [--dry-run] [--allow-paid]");
            return ExitCode::from(2);
        }
        let (fs, env) = match self.facades() {
            Ok(pair) => pair,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::from(1);
            }
        };
        let feeds = match load_definitions_with(&*fs, &*env) {
            Ok(feeds) => feeds,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::from(1);
            }
        };
        let Some(feed) = feeds.iter().find(|feed| feed.id == id) else {
            let known = feeds
                .iter()
                .map(|feed| feed.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            eprintln!("error: unknown feed '{id}'");
            eprintln!("hint: known feeds: {known}");
            return ExitCode::from(1);
        };
        if feed.paid && !allow_paid {
            eprintln!("error: feed '{}' is paid/licence-gated", feed.id);
            eprintln!("hint: pass --allow-paid to enable it explicitly");
            return ExitCode::from(1);
        }

        let sources_dir = Path::new(APT_SOURCES_DIR);
        let keyring_dir = Path::new(PANTRY_KEYRING_DIR);
        let stanzas = current_source_stanzas(&*fs);
        let conflicts = unmanaged_conflicts(feed, &stanzas);
        if !conflicts.is_empty() {
            eprintln!(
                "error: feed '{}' is already configured by an unmanaged source:",
                feed.id
            );
            for conflict in &conflicts {
                eprintln!("  {} — {}", conflict.file, join_unique(&conflict.uris));
            }
            eprintln!("hint: remove or disable that source first — pantry will not overwrite it");
            let trusted = trusted_keyring_paths(&*fs);
            for line in conflict_removal_lines(feed, &conflicts, &stanzas, &trusted, &|path| {
                fs.read(Path::new(path)).ok()
            }) {
                eprintln!("{line}");
            }
            return ExitCode::from(1);
        }

        let sources_path = managed_sources_path(sources_dir, &feed.id);
        let key_path = managed_key_path(keyring_dir, &feed.id);
        let sources_content = render_sources(feed, &key_path);
        let key_content = feed::key_file_content(&feed.key);

        if dry_run {
            println!("pantry feeds apply {} (dry-run)", feed.id);
            if feed.paid {
                println!("paid feed — allowed via --allow-paid");
            }
            println!("\n→ {} (would write):\n", sources_path.display());
            print!("{sources_content}");
            println!(
                "\n→ {} (would write: {} bytes, key {})",
                key_path.display(),
                key_content.len(),
                feed.fingerprints.join(", ")
            );
            println!("\nnext:");
            println!("  sudo apt update");
            if feed.packages.is_empty() {
                println!("  # then install your packages with `sudo apt install <package>`");
            } else {
                println!("  sudo apt install {}", feed.packages.join(" "));
            }
            println!("revert: sudo pantry feeds remove {}", feed.id);
            return ExitCode::SUCCESS;
        }

        let root = backup_root(&*env);
        let backups = match write_managed_pair(
            &*fs,
            (&sources_path, &sources_content),
            (&key_path, &key_content),
            &root,
        ) {
            Ok(backups) => backups,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::from(1);
            }
        };

        eprintln!("pantry feeds apply {} — wrote:", feed.id);
        eprintln!("  {}", sources_path.display());
        eprintln!("  {}", key_path.display());
        if let Some(root) = &backups.root {
            eprintln!("  backup manifest: {}/MANIFEST.txt", root.display());
        }
        eprintln!("\nnext:");
        eprintln!("  sudo apt update");
        if feed.packages.is_empty() {
            eprintln!("  # then install your packages with `sudo apt install <package>`");
        } else {
            eprintln!("  sudo apt install {}", feed.packages.join(" "));
        }
        eprintln!("revert: sudo pantry feeds remove {}", feed.id);
        ExitCode::SUCCESS
    }

    fn remove(&self, id: &str, dry_run: bool) -> ExitCode {
        if !feed::valid_feed_id(id) {
            eprintln!("error: invalid feed id '{id}'");
            eprintln!("hint: use letters, digits, '-' or '_'");
            eprintln!("usage: pantry feeds remove <id> [--dry-run]");
            return ExitCode::from(2);
        }
        let (fs, env) = match self.facades() {
            Ok(pair) => pair,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::from(1);
            }
        };
        let feeds = match load_definitions_with(&*fs, &*env) {
            Ok(feeds) => feeds,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::from(1);
            }
        };
        if !feeds.iter().any(|feed| feed.id == id) {
            let known = feeds
                .iter()
                .map(|feed| feed.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            eprintln!("error: unknown feed '{id}'");
            eprintln!("hint: known feeds: {known}");
            return ExitCode::from(1);
        }
        let sources_dir = Path::new(APT_SOURCES_DIR);
        let keyring_dir = Path::new(PANTRY_KEYRING_DIR);
        let root = backup_root(&*env);
        let outcome = match remove_managed(&*fs, sources_dir, keyring_dir, id, dry_run, &root) {
            Ok(outcome) => outcome,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::from(1);
            }
        };

        if dry_run {
            println!("pantry feeds remove {id} (dry-run)");
            for path in &outcome.targets {
                if outcome.existed.contains(path) {
                    println!("  would delete {}", path.display());
                } else {
                    println!("  absent (would skip) {}", path.display());
                }
            }
            println!(
                "note: dpkg packages installed from this feed are not uninstalled; they stay and simply stop receiving updates."
            );
            return ExitCode::SUCCESS;
        }

        if outcome.existed.is_empty() {
            eprintln!(
                "pantry feeds remove {id}: nothing to remove ({} and {} are absent)",
                outcome.targets[0].display(),
                outcome.targets[1].display()
            );
        } else {
            eprintln!("pantry feeds remove {id} — removed:");
            for path in &outcome.removed {
                eprintln!("  {}", path.display());
            }
            if let Some(root) = &outcome.backups.root {
                eprintln!("  backup manifest: {}/MANIFEST.txt", root.display());
            }
            eprintln!("revert: {}", revert_remove_command(&outcome.backups));
        }
        eprintln!(
            "note: dpkg packages installed from this feed were NOT uninstalled; they remain installed and simply stop receiving updates."
        );
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facades::filesystem::StdFilesystem;
    use std::fs;

    const SYNTHETIC_KEY: &str = "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\nxgYEAAAAAAE=\n-----END PGP PUBLIC KEY BLOCK-----\n";
    const SYNTHETIC_FP: &str = "BCC1653DA4E4393ADE89C8208E6D399CC45DFE81";
    const OTHER_KEY: &str = "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\nxgYEAAAAAAI=\n-----END PGP PUBLIC KEY BLOCK-----\n";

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

    fn stanza(file: &str, uri: &str, signed_by: &[&str]) -> SourceStanza {
        SourceStanza {
            file: file.into(),
            uris: vec![uri.into()],
            enabled: true,
            signed_by: signed_by.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn report_matches_mismatch_absent_and_unmanaged() {
        let matching_feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let missing_feed = FeedDef::parse(
            &feed_fixture("absent-feed", "")
                .replace("https://example.test/repo", "https://absent.test/repo"),
        )
        .unwrap();
        let feeds = vec![matching_feed, missing_feed];

        let stanzas = vec![
            stanza(
                "/etc/apt/sources.list.d/demo.sources",
                "https://example.test/repo/",
                &["/etc/apt/keyrings/demo.asc"],
            ),
            stanza(
                "/etc/apt/sources.list.d/other.sources",
                "https://other.test/repo",
                &[],
            ),
        ];

        let matching_report = build_report(&feeds, &stanzas, &[], &|path| {
            if path == "/etc/apt/keyrings/demo.asc" {
                Some(SYNTHETIC_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(matching_report.contains("vendor  demo.sources\n"));
        assert!(matching_report.contains("absent-feed  absent  —\n"));
        assert!(matching_report.contains("unmanaged sources (1):"));
        assert!(matching_report.contains("other.sources — https://other.test/repo"));
        assert!(!matching_report.contains("demo.sources —"));

        let mismatch_report = build_report(&feeds, &stanzas, &[], &|path| {
            if path == "/etc/apt/keyrings/demo.asc" {
                Some(OTHER_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(mismatch_report.contains("vendor  demo.sources — key-mismatch"));

        let absent_key_report = build_report(&feeds, &stanzas, &[], &|_| None);
        assert!(absent_key_report.contains("vendor  demo.sources — key-absent"));
    }

    #[test]
    fn conflict_removal_lines_cover_sole_key_shared_key_trusted_keyring_and_sources_list() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let conflict = stanza(
            "/etc/apt/sources.list.d/demo.list",
            "https://example.test/repo",
            &["/etc/apt/keyrings/demo.gpg"],
        );
        let lines = conflict_removal_lines(
            &feed,
            std::slice::from_ref(&conflict),
            std::slice::from_ref(&conflict),
            &[],
            &|_| None,
        );
        assert_eq!(
            lines,
            vec!["  sudo rm -f '/etc/apt/sources.list.d/demo.list' '/etc/apt/keyrings/demo.gpg'"]
        );

        // A key another source file still references is left alone.
        let other = stanza(
            "/etc/apt/sources.list.d/other.list",
            "https://other.test/repo",
            &["/etc/apt/keyrings/demo.gpg"],
        );
        let lines = conflict_removal_lines(
            &feed,
            std::slice::from_ref(&conflict),
            &[conflict.clone(), other],
            &[],
            &|_| None,
        );
        assert_eq!(
            lines,
            vec!["  sudo rm -f '/etc/apt/sources.list.d/demo.list'"]
        );

        // Global trusted keyring: only a keyring file whose keys all belong to the feed.
        let global = stanza(
            "/etc/apt/sources.list.d/demo.list",
            "https://example.test/repo",
            &[],
        );
        let trusted = vec![
            "/etc/apt/trusted.gpg".to_string(),
            "/etc/apt/trusted.gpg.d/demo.asc".to_string(),
            "/etc/apt/trusted.gpg.d/debian.asc".to_string(),
        ];
        let lines = conflict_removal_lines(
            &feed,
            std::slice::from_ref(&global),
            std::slice::from_ref(&global),
            &trusted,
            &|path| {
                if path == "/etc/apt/trusted.gpg.d/demo.asc" {
                    Some(SYNTHETIC_KEY.as_bytes().to_vec())
                } else {
                    None
                }
            },
        );
        assert_eq!(
            lines,
            vec!["  sudo rm -f '/etc/apt/sources.list.d/demo.list' '/etc/apt/trusted.gpg.d/demo.asc'"]
        );

        // A sources.list conflict is an edit, never an rm of the shared file.
        let list = stanza("/etc/apt/sources.list", "https://example.test/repo", &[]);
        let lines = conflict_removal_lines(
            &feed,
            std::slice::from_ref(&list),
            std::slice::from_ref(&list),
            &[],
            &|_| None,
        );
        assert!(
            lines[0].starts_with("  edit '/etc/apt/sources.list'"),
            "{}",
            lines[0]
        );
    }

    #[test]
    fn health_warnings_cover_vendor_duplicate_and_broken_key() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let tmp = std::env::temp_dir().join(format!(
            "pantry-health-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let sources_dir = tmp.join("sources.list.d");
        let keyring_dir = tmp.join("keyrings");
        std::fs::create_dir_all(&sources_dir).unwrap();
        std::fs::create_dir_all(&keyring_dir).unwrap();

        // declared feed present via a vendor file, no pantry source / key
        let stanzas = vec![stanza(
            "/etc/apt/sources.list.d/vendor.sources",
            "https://example.test/repo",
            &[],
        )];
        let w = build_health_warnings(
            std::slice::from_ref(&feed),
            &stanzas,
            &[],
            &|_| None,
            &sources_dir,
            &keyring_dir,
        );
        assert!(w.iter().any(|x| x.contains("demo — vendor.sources")));

        // pantry source present, key missing -> pantry cannot manage it
        std::fs::write(sources_dir.join("pantry-demo.sources"), "Types: deb\n").unwrap();
        let stanzas = vec![stanza(
            &sources_dir
                .join("pantry-demo.sources")
                .display()
                .to_string(),
            "https://example.test/repo",
            &[&keyring_dir.join("pantry-demo.asc").display().to_string()],
        )];
        let w = build_health_warnings(
            std::slice::from_ref(&feed),
            &stanzas,
            &[],
            &|_| None,
            &sources_dir,
            &keyring_dir,
        );
        assert!(w.iter().any(|x| x.contains("pantry cannot manage")));

        // duplicate vendor file by key (different URI)
        let stanzas = vec![stanza(
            "/etc/apt/sources.list.d/vendor-dup.sources",
            "https://vendor.test/repo",
            &["/usr/share/keyrings/demo.gpg"],
        )];
        let w = build_health_warnings(
            std::slice::from_ref(&feed),
            &stanzas,
            &[],
            &|path| {
                if path == "/usr/share/keyrings/demo.gpg" {
                    Some(SYNTHETIC_KEY.as_bytes().to_vec())
                } else {
                    None
                }
            },
            &sources_dir,
            &keyring_dir,
        );
        assert!(w.iter().any(|x| x.contains("duplicate")));

        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn report_flags_unmanaged_duplicate_by_key_and_prints_removal() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let stanzas = vec![stanza(
            "/etc/apt/sources.list.d/demo-vendor.sources",
            "https://vendor.test/repo",
            &["/usr/share/keyrings/demo.gpg"],
        )];
        let report = build_report(&[feed], &stanzas, &[], &|path| {
            if path == "/usr/share/keyrings/demo.gpg" {
                Some(SYNTHETIC_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(report.contains("duplicate of declared feed 'demo'"));
        assert!(report.contains(
            "sudo rm -f /etc/apt/sources.list.d/demo-vendor.sources /usr/share/keyrings/demo.gpg"
        ));
    }

    #[test]
    fn report_uses_trusted_keyring_when_source_has_no_signed_by() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let stanzas = vec![stanza(
            "/etc/apt/sources.list.d/demo.list",
            "https://example.test/repo",
            &[],
        )];
        let trusted = vec!["/etc/apt/trusted.gpg.d/demo.asc".to_string()];
        let report = build_report(&[feed], &stanzas, &trusted, &|path| {
            if path == "/etc/apt/trusted.gpg.d/demo.asc" {
                Some(SYNTHETIC_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(report.contains("demo  vendor  demo.list\n"));
    }

    #[test]
    fn report_states_pantry_owner_and_duplicate() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let pantry_key = "/etc/apt/keyrings/pantry-demo.asc";
        let managed_only = vec![stanza(
            "/etc/apt/sources.list.d/pantry-demo.sources",
            "https://example.test/repo",
            &[pantry_key],
        )];
        let report = build_report(std::slice::from_ref(&feed), &managed_only, &[], &|path| {
            if path == pantry_key {
                Some(SYNTHETIC_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(report.contains("demo  pantry  pantry-demo.sources\n"));

        // A vendor copy next to pantry's file is flagged as a duplicate.
        let mut both = managed_only.clone();
        both.push(stanza(
            "/etc/apt/sources.list.d/demo.list",
            "https://example.test/repo",
            &[],
        ));
        let report = build_report(&[feed], &both, &[], &|path| {
            if path == pantry_key {
                Some(SYNTHETIC_KEY.as_bytes().to_vec())
            } else {
                None
            }
        });
        assert!(report.contains("pantry  pantry-demo.sources — duplicate: demo.list"));
    }

    #[test]
    fn report_marks_disabled_source_and_paid_feed() {
        let text = feed_fixture("demo", "").replace("paid = false", "paid = true");
        let feed = FeedDef::parse(&text).unwrap();
        let mut stanzas = vec![stanza(
            "/etc/apt/sources.list.d/demo.sources",
            "https://example.test/repo",
            &[],
        )];
        stanzas[0].enabled = false;
        let report = build_report(&[feed], &stanzas, &[], &|_| None);
        assert!(report.contains("demo  vendor  demo.sources — key-absent, disabled, paid (gated)"));
    }

    fn temp_dir(label: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "pantry-test-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        base
    }

    #[test]
    fn detects_unmanaged_source_conflict_but_allows_managed_file() {
        let feed = FeedDef::parse(&feed_fixture("demo", "")).unwrap();
        let base = temp_dir("conflicts");
        let sources_dir = base.join("sources.list.d");
        fs::create_dir_all(&sources_dir).unwrap();
        let sources_list = base.join("sources.list");

        fs::write(
            sources_dir.join("pantry-demo.sources"),
            "Types: deb\nURIs: https://example.test/repo\nSuites: stable\nComponents: main\n",
        )
        .unwrap();
        fs::write(
            sources_dir.join("other.sources"),
            "Types: deb\nURIs: https://other.test/repo\nSuites: stable\nComponents: main\n",
        )
        .unwrap();
        let mut stanzas = scan_sources(&StdFilesystem, &sources_dir);
        assert!(unmanaged_conflicts(&feed, &stanzas).is_empty());

        fs::write(
            sources_dir.join("vendor.sources"),
            "Types: deb\nURIs: https://example.test/repo/\nSuites: stable\nComponents: main\n",
        )
        .unwrap();
        stanzas = scan_sources(&StdFilesystem, &sources_dir);
        let conflicts = unmanaged_conflicts(&feed, &stanzas);
        assert_eq!(conflicts.len(), 1);
        assert!(conflicts[0].file.ends_with("vendor.sources"));

        fs::remove_file(sources_dir.join("vendor.sources")).unwrap();
        fs::write(
            &sources_list,
            "deb [signed-by=/usr/share/keyrings/x.gpg] https://example.test/repo stable main\n",
        )
        .unwrap();
        let content = fs::read_to_string(&sources_list).unwrap();
        let mut stanzas = scan_sources(&StdFilesystem, &sources_dir);
        stanzas.extend(parse_one_line(
            &content,
            &sources_list.display().to_string(),
        ));
        let conflicts = unmanaged_conflicts(&feed, &stanzas);
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].file, sources_list.display().to_string());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_scope_deletes_only_the_two_managed_files() {
        let base = temp_dir("remove-scope");
        let sources_dir = base.join("sources.list.d");
        let keyring_dir = base.join("keyrings");
        let backup_root = base.join("backup");
        let fs = StdFilesystem;
        fs::create_dir_all(&sources_dir).unwrap();
        fs::create_dir_all(&keyring_dir).unwrap();

        let managed_sources = managed_sources_path(&sources_dir, "demo");
        let managed_key = managed_key_path(&keyring_dir, "demo");
        let untouched = [
            sources_dir.join("other.sources"),
            sources_dir.join("pantry-demo-extra.sources"),
            sources_dir.join("pantry-demo.list"),
            keyring_dir.join("demo.asc"),
            keyring_dir.join("pantry-demo.asc.bak"),
        ];
        fs::write(&managed_sources, "managed sources").unwrap();
        fs::write(&managed_key, "managed key").unwrap();
        for path in &untouched {
            fs::write(path, "keep me").unwrap();
        }

        // Dry-run reports the two targets and leaves everything in place.
        let dry =
            remove_managed(&fs, &sources_dir, &keyring_dir, "demo", true, &backup_root).unwrap();
        assert_eq!(
            dry.targets,
            vec![managed_sources.clone(), managed_key.clone()]
        );
        assert_eq!(dry.existed.len(), 2);
        assert!(dry.removed.is_empty());
        assert!(managed_sources.exists() && managed_key.exists());
        assert!(!backup_root.exists());

        let outcome =
            remove_managed(&fs, &sources_dir, &keyring_dir, "demo", false, &backup_root).unwrap();
        assert_eq!(
            outcome.removed,
            vec![managed_sources.clone(), managed_key.clone()]
        );
        assert!(!managed_sources.exists());
        assert!(!managed_key.exists());
        for path in &untouched {
            assert!(path.exists(), "remove must not touch {}", path.display());
            assert_eq!(fs::read_to_string(path).unwrap(), "keep me");
        }

        // Existing files were backed up with a manifest and are restorable.
        let manifest = fs::read_to_string(backup_root.join("MANIFEST.txt")).unwrap();
        assert!(manifest.contains(&managed_sources.display().to_string()));
        assert!(manifest.contains(&managed_key.display().to_string()));
        assert_eq!(outcome.backups.entries.len(), 2);
        for (original, saved) in &outcome.backups.entries {
            let expected = if original == &managed_sources {
                "managed sources"
            } else {
                "managed key"
            };
            assert_eq!(fs::read_to_string(saved).unwrap(), expected);
        }
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn remove_rolls_back_the_first_file_when_the_second_removal_fails() {
        let base = temp_dir("remove-rollback");
        let sources_dir = base.join("sources.list.d");
        let keyring_dir = base.join("keyrings");
        let backup_root = base.join("backup");
        let fs = StdFilesystem;
        fs::create_dir_all(&sources_dir).unwrap();
        fs::create_dir_all(&keyring_dir).unwrap();
        let managed_sources = managed_sources_path(&sources_dir, "demo");
        let managed_key = managed_key_path(&keyring_dir, "demo");
        fs::write(&managed_sources, "managed sources").unwrap();
        fs::write(&managed_key, "managed key").unwrap();

        let mut calls = 0;
        let err = remove_managed_with(
            &fs,
            &sources_dir,
            &keyring_dir,
            "demo",
            false,
            &backup_root,
            |path| {
                calls += 1;
                if calls == 2 {
                    Err(std::io::Error::other("injected remove failure"))
                } else {
                    fs.remove_file(path)
                }
            },
        )
        .unwrap_err();
        assert!(err.contains("already-removed files restored"), "{err}");
        assert!(err.contains("MANIFEST.txt"), "{err}");
        // the first file is back with its original content, nothing was left half-removed
        assert_eq!(
            fs::read_to_string(&managed_sources).unwrap(),
            "managed sources"
        );
        assert_eq!(fs::read_to_string(&managed_key).unwrap(), "managed key");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn revert_command_shell_quotes_paths_with_spaces() {
        let base = temp_dir("revert space");
        let root = base.join("backup dir");
        let original = base.join("orig dir").join("pantry-demo.sources");
        fs::create_dir_all(original.parent().unwrap()).unwrap();
        fs::write(&original, "content").unwrap();
        let backups = backup_files(&StdFilesystem, std::slice::from_ref(&original), &root).unwrap();
        let saved = &backups.entries[0].1;
        let command = revert_remove_command(&backups);

        assert!(command.contains(&format!(
            "sudo mkdir -p '{}'",
            original.parent().unwrap().display()
        )));
        assert!(command.contains(&format!(
            "sudo cp '{}' '{}'",
            saved.display(),
            original.display()
        )));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn default_backup_roots_do_not_collide_within_one_second() {
        let first = default_backup_root(1_700_000_000);
        let second = default_backup_root(1_700_000_000);
        assert_ne!(first, second);
        let name = first.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.contains("1700000000"));
        assert!(name.contains(&std::process::id().to_string()));
    }

    fn assert_no_temp_files(dir: &Path) {
        for entry in fs::read_dir(dir).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            assert!(!name.contains(".tmp-"), "leftover temp file {name}");
        }
    }

    #[test]
    fn apply_rolls_back_first_file_when_second_rename_fails() {
        let base = temp_dir("apply-rollback-existing");
        let sources_dir = base.join("sources.list.d");
        let keyring_dir = base.join("keyrings");
        let backup_root = base.join("backup");
        let fs = StdFilesystem;
        fs::create_dir_all(&sources_dir).unwrap();
        fs::create_dir_all(&keyring_dir).unwrap();
        let sources_path = managed_sources_path(&sources_dir, "demo");
        let key_path = managed_key_path(&keyring_dir, "demo");
        fs::write(&sources_path, "old sources").unwrap();
        fs::write(&key_path, "old key").unwrap();

        let mut calls = 0;
        let result = write_managed_pair_with(
            &fs,
            (&sources_path, "new sources"),
            (&key_path, "new key"),
            &backup_root,
            |from, to| {
                calls += 1;
                if calls == 2 {
                    Err(std::io::Error::other("injected rename failure"))
                } else {
                    fs::rename(from, to)
                }
            },
        );
        let err = result.unwrap_err();
        assert!(err.contains("previous state restored"), "{err}");
        assert!(
            err.contains(&format!("{}/MANIFEST.txt", backup_root.display())),
            "{err}"
        );
        assert_eq!(fs::read_to_string(&sources_path).unwrap(), "old sources");
        assert_eq!(fs::read_to_string(&key_path).unwrap(), "old key");
        assert_no_temp_files(&sources_dir);
        assert_no_temp_files(&keyring_dir);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn apply_rolls_back_fresh_key_on_second_file_failure() {
        let base = temp_dir("apply-rollback-fresh");
        let sources_dir = base.join("sources.list.d");
        let keyring_dir = base.join("keyrings");
        let backup_root = base.join("backup");
        let fs = StdFilesystem;
        let sources_path = managed_sources_path(&sources_dir, "demo");
        let key_path = managed_key_path(&keyring_dir, "demo");

        let mut calls = 0;
        let result = write_managed_pair_with(
            &fs,
            (&sources_path, "new sources"),
            (&key_path, "new key"),
            &backup_root,
            |from, to| {
                calls += 1;
                if calls == 2 {
                    Err(std::io::Error::other("injected rename failure"))
                } else {
                    fs.rename(from, to)
                }
            },
        );
        let err = result.unwrap_err();
        assert!(err.contains("previous state restored"), "{err}");
        assert!(
            err.contains("no previous files existed to back up"),
            "{err}"
        );
        assert!(!sources_path.exists());
        assert!(!key_path.exists());
        assert_no_temp_files(&sources_dir);
        assert_no_temp_files(&keyring_dir);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn apply_cleans_staged_temp_and_keeps_previous_file_on_stage_failure() {
        let base = temp_dir("apply-stage-failure");
        let keyring_dir = base.join("keyrings");
        let backup_root = base.join("backup");
        let fs = StdFilesystem;
        fs::create_dir_all(&keyring_dir).unwrap();
        let key_path = managed_key_path(&keyring_dir, "demo");
        fs::write(&key_path, "old key").unwrap();

        // The sources parent is a regular file, so staging the second file fails.
        let blocked = base.join("blocked");
        fs::write(&blocked, "not a directory").unwrap();
        let sources_path = blocked.join("pantry-demo.sources");

        let err = write_managed_pair(
            &fs,
            (&sources_path, "new sources"),
            (&key_path, "new key"),
            &backup_root,
        )
        .unwrap_err();
        assert!(err.contains("no files were changed"), "{err}");
        assert!(
            err.contains(&format!("{}/MANIFEST.txt", backup_root.display())),
            "{err}"
        );
        assert_eq!(fs::read_to_string(&key_path).unwrap(), "old key");
        assert_no_temp_files(&keyring_dir);
        let _ = fs::remove_dir_all(&base);
    }
}
