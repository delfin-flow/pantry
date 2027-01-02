//! Status component: one read-only report joining the three channels. Delegated tools
//! are run through the process facade (locale-pinned); a tool failure is reported as
//! unavailable, never as healthy or absent.

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use crate::components::{config_service, env, feed_service, fs, process, profile_service};
use crate::contracts::env::Environment;
use crate::contracts::filesystem::FileSystem;
use crate::contracts::process::{CaptureOutcome, ProcessRunner};
use crate::contracts::services::{ConfigService, FeedService, ProfileService, StatusService};
use crate::domain::profile::{channel_override_lines, override_lines, plan_line};
use crate::registry::Registry;

const APT_SOURCES_DIR: &str = "/etc/apt/sources.list.d";
const APT_LIST_LIMIT: usize = 15;

pub struct StatusComponent {
    registry: Arc<Registry>,
}

impl StatusComponent {
    pub fn new(registry: Arc<Registry>) -> Self {
        Self { registry }
    }
}

/// The Soar package bin dir, relative to `$HOME`.
pub const SOAR_BIN_REL: &str = ".local/share/soar/bin";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathState {
    Missing,
    OnPath,
    OffPath,
}

fn on_path(env: &dyn Environment, dir: &Path) -> bool {
    let Some(paths) = env.var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|entry| entry == dir)
}

pub fn path_state(fs: &dyn FileSystem, env: &dyn Environment) -> PathState {
    let Some(home) = env.home() else {
        return PathState::Missing;
    };
    let dir = home.join(SOAR_BIN_REL);
    if !fs.is_dir(&dir) {
        return PathState::Missing;
    }
    if on_path(env, &dir) {
        PathState::OnPath
    } else {
        PathState::OffPath
    }
}

pub fn path_warning_with(fs: &dyn FileSystem, env: &dyn Environment) -> Option<String> {
    matches!(path_state(fs, env), PathState::OffPath).then(|| {
        format!(
            "PATH — ~/{SOAR_BIN_REL} is not on PATH; re-run the pantry installer or add it to ~/.profile"
        )
    })
}

fn path_report(fs: &dyn FileSystem, env: &dyn Environment) -> String {
    match path_state(fs, env) {
        PathState::Missing => format!("~/{SOAR_BIN_REL} not created yet (no Soar packages)"),
        PathState::OnPath => format!("~/{SOAR_BIN_REL} on PATH"),
        PathState::OffPath => format!(
            "~/{SOAR_BIN_REL} not on PATH — add it to ~/.profile (the pantry installer does)"
        ),
    }
}

fn bin_report(env: &dyn Environment) -> String {
    let Some(exe) = env.current_exe() else {
        return "unknown".to_string();
    };
    let Some(dir) = exe.parent() else {
        return "unknown".to_string();
    };
    if on_path(env, dir) {
        format!("{} on PATH", dir.display())
    } else {
        format!("{} not on PATH — reinstall with install.sh", dir.display())
    }
}

fn host_name(fs: &dyn FileSystem, env: &dyn Environment) -> String {
    if let Ok(raw) = fs.read_to_string(Path::new("/etc/hostname")) {
        let name = raw.trim();
        if !name.is_empty() {
            return name.to_string();
        }
    }
    env.var("HOSTNAME")
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

enum CmdResult {
    Output(String),
    NotFound,
    Failed(String),
}

fn run_command(process: &dyn ProcessRunner, program: &str, args: &[&str]) -> CmdResult {
    match process.capture(program, args) {
        CaptureOutcome::Success(stdout) => CmdResult::Output(stdout),
        CaptureOutcome::NotFound => CmdResult::NotFound,
        CaptureOutcome::Failed { detail, .. } => CmdResult::Failed(detail),
    }
}

fn soar_section(process: &dyn ProcessRunner) -> bool {
    println!("Soar (release-assets)");

    match run_command(
        process,
        "soar",
        &["info", "--count", "--no-color", "--no-progress"],
    ) {
        CmdResult::NotFound => {
            println!("  not installed");
            return true;
        }
        CmdResult::Failed(err) => {
            println!("  installed: unavailable ({err})");
            return false;
        }
        CmdResult::Output(stdout) => match parse_soar_count(&stdout) {
            Some(count) => println!("  installed: {count}"),
            None => {
                println!("  installed: unavailable (unexpected `soar info --count` output)");
                return false;
            }
        },
    }

    match run_command(
        process,
        "soar",
        &["update", "--check", "--no-color", "--no-progress"],
    ) {
        CmdResult::NotFound => {
            println!("  updates: unavailable (soar disappeared)");
            false
        }
        CmdResult::Failed(err) => {
            println!("  updates: unavailable ({err})");
            false
        }
        CmdResult::Output(stdout) => {
            let updates = parse_soar_updates(&stdout);
            println!("  updates: {}", updates.len());
            for update in updates.iter().take(APT_LIST_LIMIT) {
                println!("    {} {} -> {}", update.name, update.current, update.new);
            }
            if updates.len() > APT_LIST_LIMIT {
                println!(
                    "    … {} more (run `soar update --check`)",
                    updates.len() - APT_LIST_LIMIT
                );
            }
            true
        }
    }
}

fn apt_section(process: &dyn ProcessRunner) -> bool {
    println!("apt (native)");

    // `apt` is the source of truth for upgradable packages; never re-derive it.
    let apt = match run_command(process, "apt", &["list", "--upgradable"]) {
        CmdResult::NotFound => {
            println!("  not installed");
            return true;
        }
        CmdResult::Failed(err) => {
            println!("  upgradable: unavailable ({err})");
            return false;
        }
        CmdResult::Output(stdout) => Some(stdout),
    };

    match run_command(process, "dpkg-query", &["-W", "-f=${binary:Package}\n"]) {
        CmdResult::Output(stdout) => {
            let count = parse_dpkg_count(&stdout);
            println!("  installed: {count} (dpkg)");
        }
        CmdResult::NotFound => println!("  installed: unavailable (dpkg-query is not on PATH)"),
        CmdResult::Failed(err) => println!("  installed: unavailable ({err})"),
    }

    let upgrades = parse_apt_upgradable(apt.as_deref().unwrap_or_default());
    println!("  upgradable: {}", upgrades.len());
    for item in upgrades.iter().take(APT_LIST_LIMIT) {
        match &item.old_version {
            Some(old) => println!("    {} {} -> {}", item.name, old, item.new_version),
            None => println!("    {} -> {}", item.name, item.new_version),
        }
    }
    if upgrades.len() > APT_LIST_LIMIT {
        println!(
            "    … {} more (run `apt list --upgradable`)",
            upgrades.len() - APT_LIST_LIMIT
        );
    }
    true
}

/// Best-effort section: a broken feed registry is reported here but never changes
/// `pantry status`'s exit code (feeds is the least-critical channel; see docs/cli.md).
fn feeds_section(fs: &dyn FileSystem, feeds: &dyn FeedService) {
    println!("Feeds (third-party apt sources)");
    match feeds.load_definitions() {
        Ok(defs) => println!("  definitions: {}", defs.len()),
        Err(err) => println!("  definitions: unavailable ({err})"),
    }

    let state = inspect_feeds(fs, Path::new(APT_SOURCES_DIR));
    if !state.dir_present {
        println!("  sources: {APT_SOURCES_DIR} not present");
        return;
    }

    println!("  managed: {}", state.managed.len());
    if !state.managed.is_empty() {
        println!("  managed sources: {}", join_names(&state.managed));
    }
}

fn profile_section(configs: &dyn ConfigService, profiles: &dyn ProfileService) {
    let config = match configs.load() {
        Ok(config) => config,
        Err(err) => {
            println!("Profile");
            println!("  unavailable ({err})");
            return;
        }
    };
    if config.active_profiles.is_empty() {
        return;
    }
    let policy = match profiles.effective(&config) {
        Ok(policy) => policy,
        Err(err) => {
            println!("Profile ({})", config.active_profiles.join(", "));
            println!("  unavailable ({err})");
            return;
        }
    };
    println!("Profile ({})", config.active_profiles.join(", "));
    for id in &policy.missing {
        println!("  missing profile: {id} — run 'pantry profile list'");
    }
    if policy.pins.is_empty() {
        println!("  no pins");
        return;
    }
    for status in profiles.evaluate(&policy.pins, &policy) {
        println!("  {}", plan_line(&status));
    }
    for line in override_lines(&policy.overrides) {
        println!("  note: {line}");
    }
    for line in channel_override_lines(&policy.channel_overrides) {
        println!("  note: {line}");
    }
}

fn join_names(names: &[String]) -> String {
    const LIMIT: usize = 12;
    let shown = names.iter().take(LIMIT).cloned().collect::<Vec<_>>();
    let mut text = shown.join(", ");
    if names.len() > LIMIT {
        text.push_str(&format!(", … {} more", names.len() - LIMIT));
    }
    text
}

#[derive(Debug, Default, PartialEq)]
struct FeedState {
    dir_present: bool,
    managed: Vec<String>,
    unmanaged: Vec<String>,
}

fn inspect_feeds(fs: &dyn FileSystem, dir: &Path) -> FeedState {
    let mut state = FeedState::default();
    let Ok(entries) = fs.read_dir(dir) else {
        return state;
    };
    state.dir_present = true;

    let names: Vec<String> = entries
        .into_iter()
        .map(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect();
    let (managed, unmanaged) = classify_sources(names);
    state.managed = managed;
    state.unmanaged = unmanaged;
    state
}

fn classify_sources<I>(names: I) -> (Vec<String>, Vec<String>)
where
    I: IntoIterator<Item = String>,
{
    let mut managed = Vec::new();
    let mut unmanaged = Vec::new();
    for name in names {
        let Some(stem) = name.strip_suffix(".sources") else {
            continue;
        };
        if stem.starts_with("pantry-") {
            managed.push(stem.to_string());
        } else {
            unmanaged.push(stem.to_string());
        }
    }
    managed.sort();
    unmanaged.sort();
    (managed, unmanaged)
}

#[derive(Debug, PartialEq)]
struct SoarUpdate {
    name: String,
    current: String,
    new: String,
}

fn parse_soar_count(stdout: &str) -> Option<usize> {
    stdout
        .lines()
        .rev()
        .find_map(|line| line.trim().parse::<usize>().ok())
}

fn parse_soar_updates(stdout: &str) -> Vec<SoarUpdate> {
    let mut updates = Vec::new();
    for line in stdout.lines() {
        let line = line.trim();
        let Some((left, new)) = line.split_once(" -> ") else {
            continue;
        };
        let Some((name, current)) = left.rsplit_once(": ") else {
            continue;
        };
        let name = name.trim();
        let current = current.trim();
        let new = new.trim();
        if !name.is_empty() && !current.is_empty() && !new.is_empty() {
            updates.push(SoarUpdate {
                name: name.to_string(),
                current: current.to_string(),
                new: new.to_string(),
            });
        }
    }
    updates.sort_by(|a, b| a.name.cmp(&b.name));
    updates
}

#[derive(Debug, PartialEq)]
struct AptUpgrade {
    name: String,
    old_version: Option<String>,
    new_version: String,
}

fn parse_apt_upgradable(stdout: &str) -> Vec<AptUpgrade> {
    let mut upgrades = Vec::new();
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("Listing") || line.starts_with("WARNING") {
            continue;
        }
        let Some((head, rest)) = line.split_once(' ') else {
            continue;
        };
        let Some((name, _archive)) = head.split_once('/') else {
            continue;
        };
        if name.is_empty() || name.contains(' ') {
            continue;
        }
        let mut parts = rest.split_whitespace();
        let Some(new_version) = parts.next() else {
            continue;
        };
        let Some(_arch) = parts.next() else {
            continue;
        };
        let old_version = line
            .split_once("upgradable from:")
            .map(|(_, tail)| tail.trim().trim_end_matches(']').trim().to_string())
            .filter(|value| !value.is_empty());
        upgrades.push(AptUpgrade {
            name: name.to_string(),
            old_version,
            new_version: new_version.to_string(),
        });
    }
    upgrades.sort_by(|a, b| a.name.cmp(&b.name));
    upgrades
}

fn parse_dpkg_count(stdout: &str) -> usize {
    stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count()
}

impl StatusService for StatusComponent {
    fn run(&self) -> ExitCode {
        let (Ok(fs), Ok(env), Ok(process)) = (
            fs(&self.registry),
            env(&self.registry),
            process(&self.registry),
        ) else {
            eprintln!("error: a status capability is not registered");
            return ExitCode::from(1);
        };
        let mut healthy = true;

        println!(
            "pantry status — {} ({}-linux)",
            host_name(&*fs, &*env),
            env.arch()
        );
        println!();

        if !soar_section(&*process) {
            healthy = false;
        }
        println!();

        if !apt_section(&*process) {
            healthy = false;
        }
        println!();

        if let Ok(feeds) = feed_service(&self.registry) {
            feeds_section(&*fs, &*feeds);
        } else {
            println!("Feeds (third-party apt sources)");
            println!("  definitions: unavailable (feed service missing)");
        }
        println!();

        let configs = config_service(&self.registry);
        let profiles = profile_service(&self.registry);
        match (configs, profiles) {
            (Ok(configs), Ok(profiles)) => {
                let active = configs
                    .load()
                    .map(|config| !config.active_profiles.is_empty())
                    .unwrap_or(false);
                if active {
                    profile_section(&*configs, &*profiles);
                    println!();
                }
            }
            _ => {
                if let Ok(configs) = config_service(&self.registry) {
                    let active = configs
                        .load()
                        .map(|config| !config.active_profiles.is_empty())
                        .unwrap_or(false);
                    if active {
                        println!("Profile");
                        println!("  unavailable (profile service missing)");
                        println!();
                    }
                }
            }
        }

        println!("Setup");
        println!("  pantry: {}", bin_report(&*env));
        println!("  PATH: {}", path_report(&*fs, &*env));

        if healthy {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        }
    }

    fn path_warning(&self) -> Option<String> {
        let fs = fs(&self.registry).ok()?;
        let env = env(&self.registry).ok()?;
        path_warning_with(&*fs, &*env)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_debian_apt_upgradable() {
        let output = "\
Listing...
curl/trixie-updates 8.5.0-2 amd64 [upgradable from: 8.5.0-1]
libc6/stable-security 2.41-12 amd64 [upgradable from: 2.41-11]
";
        assert_eq!(
            parse_apt_upgradable(output),
            vec![
                AptUpgrade {
                    name: "curl".into(),
                    old_version: Some("8.5.0-1".into()),
                    new_version: "8.5.0-2".into(),
                },
                AptUpgrade {
                    name: "libc6".into(),
                    old_version: Some("2.41-11".into()),
                    new_version: "2.41-12".into(),
                },
            ]
        );
    }

    #[test]
    fn parses_apt_upgradable_and_skips_noise() {
        let output = "\
Listing...
W: some warning
code/stable 1.151.0 amd64 [upgradable from: 1.148.0]
weird line without slash
";
        let parsed = parse_apt_upgradable(output);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "code");
        assert_eq!(parsed[0].old_version.as_deref(), Some("1.148.0"));
    }

    #[test]
    fn parses_soar_updates_and_ignores_status_lines() {
        let output = "\
✓ soarpkgs: synced
fastfetch: 2.72.0 -> 2.73.0
neovim: 0.12.6 -> 0.13.0
No packages to update.
";
        assert_eq!(
            parse_soar_updates(output),
            vec![
                SoarUpdate {
                    name: "fastfetch".into(),
                    current: "2.72.0".into(),
                    new: "2.73.0".into(),
                },
                SoarUpdate {
                    name: "neovim".into(),
                    current: "0.12.6".into(),
                    new: "0.13.0".into(),
                },
            ]
        );
    }

    #[test]
    fn sorts_report_lists_by_name() {
        let apt = "\
Listing...
zlib1g/trixie 1:1.3.1 amd64 [upgradable from: 1:1.3]
curl/trixie-updates 8.5.0-2 amd64 [upgradable from: 8.5.0-1]
";
        let names: Vec<_> = parse_apt_upgradable(apt)
            .into_iter()
            .map(|item| item.name)
            .collect();
        assert_eq!(names, vec!["curl", "zlib1g"]);

        let soar = "\
neovim: 0.12.6 -> 0.13.0
fastfetch: 2.72.0 -> 2.73.0
";
        let names: Vec<_> = parse_soar_updates(soar)
            .into_iter()
            .map(|item| item.name)
            .collect();
        assert_eq!(names, vec!["fastfetch", "neovim"]);
    }

    #[test]
    fn parses_soar_empty_output() {
        assert_eq!(parse_soar_count("0\n"), Some(0));
        assert_eq!(parse_soar_count("3\n"), Some(3));
        assert_eq!(parse_soar_count("not a number\n"), None);
        assert!(parse_soar_updates("No packages to update.\n").is_empty());
    }

    #[test]
    fn classifies_managed_and_unmanaged_sources() {
        let names = [
            "debian.sources",
            "docker.sources",
            "pantry-microsoft-edge.sources",
            "docker.list",
        ]
        .into_iter()
        .map(str::to_string);
        let (managed, unmanaged) = classify_sources(names);
        assert_eq!(managed, vec!["pantry-microsoft-edge"]);
        assert_eq!(unmanaged, vec!["debian", "docker"]);
    }
}
