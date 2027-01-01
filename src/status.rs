//! `pantry status` — one read-only report joining the three channels.
//!
//! Soar reports its own installed/update state, apt reports its upgradable set, and
//! feeds reports the declared feed registry plus the state of `/etc/apt/sources.list.d`.
//! Nothing here resolves versions, writes files, or asks for root.

use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode, Output};

const APT_SOURCES_DIR: &str = "/etc/apt/sources.list.d";
const APT_LIST_LIMIT: usize = 15;

pub fn run() -> ExitCode {
    let mut healthy = true;

    println!(
        "pantry status — {} ({}-linux)",
        host_name(),
        std::env::consts::ARCH
    );
    println!();

    if !soar_section() {
        healthy = false;
    }
    println!();

    if !apt_section() {
        healthy = false;
    }
    println!();

    feeds_section();
    println!();

    profile_section();
    if profile_configured() {
        println!();
    }

    setup_section();

    if healthy {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn host_name() -> String {
    if let Ok(raw) = fs::read_to_string("/etc/hostname") {
        let name = raw.trim();
        if !name.is_empty() {
            return name.to_string();
        }
    }
    std::env::var("HOSTNAME")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

enum CmdResult {
    Output(String),
    NotFound,
    Failed(String),
}

fn run_command(program: &str, args: &[&str], locale_c: bool) -> CmdResult {
    let mut command = Command::new(program);
    command.args(args);
    if locale_c {
        command.env("LC_ALL", "C");
    }
    match command.output() {
        Ok(Output {
            status,
            stdout,
            stderr,
        }) => {
            if status.success() {
                CmdResult::Output(String::from_utf8_lossy(&stdout).into_owned())
            } else {
                let detail = String::from_utf8_lossy(&stderr).trim().to_string();
                let detail = if detail.is_empty() {
                    let out = String::from_utf8_lossy(&stdout).trim().to_string();
                    if out.is_empty() {
                        format!("exit status {status}")
                    } else {
                        out
                    }
                } else {
                    detail
                };
                CmdResult::Failed(first_line(&detail))
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => CmdResult::NotFound,
        Err(err) => CmdResult::Failed(err.to_string()),
    }
}

fn first_line(text: &str) -> String {
    text.lines()
        .next()
        .unwrap_or(text)
        .trim()
        .to_string()
}

fn soar_section() -> bool {
    println!("Soar (release-assets)");

    match run_command(
        "soar",
        &["info", "--count", "--no-color", "--no-progress"],
        true,
    ) {
        CmdResult::NotFound => {
            println!("  not installed");
            return true;
        }
        CmdResult::Failed(err) => {
            // Upstream fixed the v0.14.2 `soar info --count` nul-byte bug in v0.15.0;
            // the installed count comes directly from `--count`, with no JSON fallback.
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
        "soar",
        &["update", "--check", "--no-color", "--no-progress"],
        true,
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
                println!(
                    "    {} {} -> {}",
                    update.name, update.current, update.new
                );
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

fn apt_section() -> bool {
    println!("apt (native)");

    // `apt` is the source of truth for upgradable packages; never re-derive it.
    let apt = match run_command("apt", &["list", "--upgradable"], true) {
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

    if let CmdResult::Output(stdout) = run_command(
        "dpkg-query",
        &["-W", "-f=${binary:Package}\n"],
        true,
    ) {
        let count = parse_dpkg_count(&stdout);
        println!("  installed: {count} (dpkg)");
    }

    let upgrades = parse_apt_upgradable(apt.as_deref().unwrap_or_default());
    println!("  upgradable: {}", upgrades.len());
    for item in upgrades.iter().take(APT_LIST_LIMIT) {
        match &item.old_version {
            Some(old) => println!(
                "    {} {} -> {}",
                item.name, old, item.new_version
            ),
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
fn feeds_section() {
    println!("Feeds (third-party apt sources)");
    match crate::feeds::load_definitions() {
        Ok(defs) => println!("  definitions: {}", defs.len()),
        Err(err) => println!("  definitions: unavailable ({err})"),
    }

    let state = inspect_feeds(Path::new(APT_SOURCES_DIR));
    if !state.dir_present {
        println!("  sources: {APT_SOURCES_DIR} not present");
        return;
    }

    println!("  managed: {}", state.managed.len());
    if !state.managed.is_empty() {
        println!("  managed sources: {}", join_names(&state.managed));
    }
}

fn profile_configured() -> bool {
    crate::config::load()
        .map(|config| !config.active_profiles.is_empty())
        .unwrap_or(false)
}

fn profile_section() {
    let config = match crate::config::load() {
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
    let policy = match crate::profile::effective(&config) {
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
    for status in crate::profile::evaluate(&policy.pins, &policy) {
        println!("  {}", crate::profile::plan_line(&status));
    }
    for line in crate::profile::override_lines(&policy.overrides) {
        println!("  note: {line}");
    }
    for line in crate::profile::channel_override_lines(&policy.channel_overrides) {
        println!("  note: {line}");
    }
}

fn setup_section() {
    println!("Setup");
    println!("  pantry: {}", crate::path::bin_report());
    println!("  PATH: {}", crate::path::path_report());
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

fn inspect_feeds(dir: &Path) -> FeedState {
    let mut state = FeedState::default();
    let Ok(entries) = fs::read_dir(dir) else {
        return state;
    };
    state.dir_present = true;

    let names: Vec<String> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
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
            .map(|(_, tail)| {
                tail.trim()
                    .trim_end_matches(']')
                    .trim()
                    .to_string()
            })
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
    stdout.lines().filter(|line| !line.trim().is_empty()).count()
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
        assert_eq!(
            inspect_feeds(Path::new("/definitely/not/here")),
            FeedState::default()
        );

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
