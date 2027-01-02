//! `pantry profile <list|show|test|apply>` — argument surface over the profile service.

use std::process::ExitCode;

use crate::commands::{args, help};
use crate::components::{config_service, profile_service};
use crate::contracts::services::ProfileService;
use crate::domain::config::Config;
use crate::domain::profile::{
    channel_override_lines, channel_overrides_for, override_lines, overrides_for,
};
use crate::registry::Registry;

pub fn command(registry: &Registry, args: &[String]) -> ExitCode {
    let (action, rest, literal) = args::split_action(args);
    let Some(action) = action else {
        return args::usage_error(
            "missing profile action",
            "run 'pantry profile --help'",
            "pantry profile <list|show|test|apply>",
        );
    };
    if !literal && matches!(action, "help" | "--help" | "-h") {
        print!("{}", help::HELP_PROFILE);
        return ExitCode::SUCCESS;
    }
    if args::help_requested(rest) {
        print!("{}", help::HELP_PROFILE);
        return ExitCode::SUCCESS;
    }
    let profiles = match profile_service(registry) {
        Ok(service) => service,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };
    let configs = match config_service(registry) {
        Ok(service) => service,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };
    let config = match configs.load() {
        Ok(config) => config,
        Err(err) => {
            eprintln!("error: {err}");
            eprintln!("hint: run 'pantry config test' or 'pantry config fresh'");
            return ExitCode::from(1);
        }
    };

    match action {
        "list" => {
            if let Err(message) = args::parse_with(rest, &[], 0) {
                return args::usage_error(
                    &message,
                    "run 'pantry profile --help'",
                    "pantry profile list",
                );
            }
            list(&*profiles, &config)
        }
        "show" => with_one_id(rest, "show", |id| show(&*profiles, &config, id)),
        "test" => with_one_id(rest, "test", |id| test(&*profiles, id)),
        "apply" => {
            let parsed = match args::parse_with(rest, &["--dry-run"], 1) {
                Ok(parsed) => parsed,
                Err(message) => {
                    return args::usage_error(
                        &message,
                        "run 'pantry profile --help'",
                        "pantry profile apply <id> [--dry-run]",
                    );
                }
            };
            let Some(id) = parsed.positionals.first() else {
                return args::usage_error(
                    "missing profile id",
                    "run 'pantry profile --help'",
                    "pantry profile apply <id> [--dry-run]",
                );
            };
            profiles.apply(id, &config, parsed.has_flag("--dry-run"))
        }
        other => {
            let mut message = format!("error: unknown profile action '{other}'");
            if let Some(suggestion) = args::closest(other, &["list", "show", "test", "apply"]) {
                message.push_str(&format!("\nhint: did you mean '{suggestion}'?"));
            }
            eprintln!("{message}");
            eprintln!("hint: run 'pantry profile --help'");
            eprintln!("usage: pantry profile <list|show|test|apply>");
            ExitCode::from(2)
        }
    }
}

fn with_one_id(rest: &[String], action: &str, handler: impl FnOnce(&str) -> ExitCode) -> ExitCode {
    let parsed = match args::parse_with(rest, &[], 1) {
        Ok(parsed) => parsed,
        Err(message) => {
            let usage = format!("pantry profile {action} <id>");
            return args::usage_error(&message, "run 'pantry profile --help'", &usage);
        }
    };
    let Some(id) = parsed.positionals.first() else {
        let usage = format!("pantry profile {action} <id>");
        return args::usage_error("missing profile id", "run 'pantry profile --help'", &usage);
    };
    handler(id)
}

fn list(profiles: &dyn ProfileService, config: &Config) -> ExitCode {
    let set = match profiles.load_all() {
        Ok(set) => set,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };
    if set.profiles.is_empty() {
        println!("no profiles found");
        if let Some(dir) = profiles.local_profiles_dir() {
            println!(
                "place <id>.toml in {} (or install a channel package that carries one)",
                dir.display()
            );
        }
        return ExitCode::SUCCESS;
    }
    println!("Profiles ({})", set.profiles.len());
    for profile in &set.profiles {
        let active = config
            .active_profiles
            .iter()
            .position(|id| id == &profile.id)
            .map(|index| format!("active #{}", index + 1))
            .unwrap_or_else(|| "—".to_string());
        let mut extras: Vec<String> = Vec::new();
        extras.push(format!("{} pin(s)", profile.pins.len()));
        if let Some(version) = &profile.version {
            extras.push(format!("version {version}"));
        }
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
    for note in &set.notes {
        println!("  {note}");
    }
    ExitCode::SUCCESS
}

fn show(profiles: &dyn ProfileService, config: &Config, id: &str) -> ExitCode {
    let set = match profiles.load_all() {
        Ok(set) => set,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };
    let Some(profile) = set.profiles.iter().find(|profile| profile.id == id) else {
        eprintln!("error: profile '{id}' not found");
        eprintln!("hint: run 'pantry profile list'");
        return ExitCode::from(1);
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
    let checks = profiles.channel_checks(profile);
    if !checks.lines.is_empty() {
        println!("  channels:");
        for line in &checks.lines {
            println!("{line}");
        }
    }
    if !profile.ignore.is_empty() {
        println!("  audit ignore: {}", profile.ignore.join(", "));
    }
    for line in override_lines(&overrides_for(profile, &config.pins)) {
        println!("  note: {line}");
    }
    for line in channel_override_lines(&channel_overrides_for(profile, &config.channels)) {
        println!("  note: {line}");
    }
    for note in &set.notes {
        if note.contains(&format!("'{}'", profile.id)) {
            println!("  {note}");
        }
    }
    ExitCode::SUCCESS
}

fn test(profiles: &dyn ProfileService, id: &str) -> ExitCode {
    let set = match profiles.load_all() {
        Ok(set) => set,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };
    let Some(profile) = set.profiles.iter().find(|profile| profile.id == id) else {
        eprintln!("error: profile '{id}' not found");
        eprintln!("hint: run 'pantry profile list'");
        return ExitCode::from(1);
    };
    let checks = profiles.channel_checks(profile);
    for note in &set.notes {
        if note.contains(&format!("'{}'", profile.id)) {
            println!("  {note}");
        }
    }
    if !checks.satisfied {
        for line in &checks.lines {
            println!("{line}");
        }
        eprintln!(
            "error: profile '{}' — required channel(s) missing",
            profile.id
        );
        return ExitCode::from(1);
    }
    println!(
        "profile ok: {} ({} pin(s), {} soar channel(s), {} feed(s), {} ignore)",
        profile.id,
        profile.pins.len(),
        profile.soar_channels.len(),
        profile.feeds.len(),
        profile.ignore.len()
    );
    for line in &checks.lines {
        println!("{line}");
    }
    ExitCode::SUCCESS
}
