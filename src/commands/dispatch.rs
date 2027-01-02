//! Top-level CLI dispatch and the one-line self-check. The surface is thin: it parses
//! arguments and resolves the service contract it needs from the registry.

use std::process::ExitCode;

use crate::commands::{args, audit, config, feeds, help, profile, status, upgrade};
use crate::components::{feed_service, status_service};
use crate::registry::Registry;

pub fn dispatch(registry: &Registry, args: &[String]) -> Result<ExitCode, String> {
    let Some(command) = args.first().map(String::as_str) else {
        print!("{}", help::USAGE);
        return Ok(ExitCode::SUCCESS);
    };
    if command == "--" {
        // an explicit terminator at the root: the next token is the command, literally
        return dispatch(registry, &args[1..]);
    }

    match command {
        "status" => Ok(status::command(registry, &args[1..])),
        "feeds" => Ok(feeds::command(registry, &args[1..])),
        "upgrade" => Ok(upgrade::command(registry, &args[1..])),
        "audit" => Ok(audit::command(registry, &args[1..])),
        "config" => Ok(config::command(registry, &args[1..])),
        "profile" => Ok(profile::command(registry, &args[1..])),
        "--version" | "-V" => {
            println!("pantry {}", crate::VERSION);
            Ok(ExitCode::SUCCESS)
        }
        "--help" | "-h" | "help" => {
            print!("{}", help::USAGE);
            Ok(ExitCode::SUCCESS)
        }
        other => Err(unknown_command(other)),
    }
}

fn unknown_command(other: &str) -> String {
    let mut message = format!("error: unknown command '{other}'");
    if let Some(suggestion) = args::closest(
        other,
        &["status", "feeds", "upgrade", "audit", "config", "profile"],
    ) {
        message.push_str(&format!("\nhint: did you mean '{suggestion}'?"));
    }
    message.push_str(
        "\nhint: run 'pantry --help' for the commands\nusage: pantry <status|feeds|upgrade|audit|config|profile>",
    );
    message
}

/// Help/version and usage errors stay clean; a real command ends with a one-line
/// self-check summary on stderr when there are feed issues.
pub fn is_self_check_exempt(args: &[String]) -> bool {
    if args::help_requested(args) {
        return true;
    }
    match args.first().map(String::as_str) {
        None => true,
        Some("--version") | Some("-V") | Some("--help") | Some("-h") | Some("help") => true,
        Some("feeds") => matches!(
            args.get(1).map(String::as_str),
            Some("audit") | Some("help") | Some("--help") | Some("-h")
        ),
        Some("audit") => true,
        _ => false,
    }
}

pub fn print_health_summary(registry: &Registry) {
    if let Ok(status) = status_service(registry) {
        if let Some(warning) = status.path_warning() {
            eprintln!("pantry: {warning}");
        }
    }
    let warnings = match feed_service(registry) {
        Ok(feeds) => feeds.health_warnings(),
        Err(err) => vec![format!("feeds: capability unavailable ({err})")],
    };
    if warnings.is_empty() {
        return;
    }
    eprintln!(
        "pantry: self-check — {} feed issue(s); run 'pantry feeds audit'",
        warnings.len()
    );
}
