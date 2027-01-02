//! `pantry feeds <audit|apply|remove>` — argument surface over the feed service.

use std::process::ExitCode;

use crate::commands::{args, help};
use crate::components::feed_service;
use crate::registry::Registry;

fn no_arguments(rest: &[String]) -> Result<(), String> {
    args::parse_with(rest, &[], 0).map(|_| ())
}

pub fn command(registry: &Registry, args: &[String]) -> ExitCode {
    let (action, rest, literal) = args::split_action(args);
    let Some(action) = action else {
        return args::usage_error(
            "missing feeds action",
            "run 'pantry feeds --help'",
            "pantry feeds <audit|apply|remove>",
        );
    };
    if !literal && matches!(action, "help" | "--help" | "-h") {
        print!("{}", help::HELP_FEEDS);
        return ExitCode::SUCCESS;
    }

    match action {
        "audit" => {
            if args::help_requested(rest) {
                print!("{}", help::HELP_FEEDS_AUDIT);
                return ExitCode::SUCCESS;
            }
            if no_arguments(rest).is_err() {
                return args::usage_error(
                    "feeds audit takes no arguments",
                    "run 'pantry feeds audit --help'",
                    "pantry feeds audit",
                );
            }
            let service = match feed_service(registry) {
                Ok(service) => service,
                Err(err) => {
                    eprintln!("error: {err}");
                    return ExitCode::from(1);
                }
            };
            match service.audit_report() {
                Ok(report) => {
                    print!("{report}");
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::from(1)
                }
            }
        }
        "apply" => {
            if args::help_requested(rest) {
                print!("{}", help::HELP_FEEDS_APPLY);
                return ExitCode::SUCCESS;
            }
            match args::parse_with(rest, &["--dry-run", "--allow-paid"], 1) {
                Ok(parsed) => {
                    let Some(id) = parsed.positionals.first() else {
                        return args::usage_error(
                            "missing feed id",
                            "run 'pantry feeds apply --help'",
                            "pantry feeds apply <id> [--dry-run] [--allow-paid]",
                        );
                    };
                    match feed_service(registry) {
                        Ok(service) => service.apply(
                            id,
                            parsed.has_flag("--dry-run"),
                            parsed.has_flag("--allow-paid"),
                        ),
                        Err(err) => {
                            eprintln!("error: {err}");
                            ExitCode::from(1)
                        }
                    }
                }
                Err(message) => args::usage_error(
                    &message,
                    "run 'pantry feeds apply --help'",
                    "pantry feeds apply <id> [--dry-run] [--allow-paid]",
                ),
            }
        }
        "remove" => {
            if args::help_requested(rest) {
                print!("{}", help::HELP_FEEDS_REMOVE);
                return ExitCode::SUCCESS;
            }
            match args::parse_with(rest, &["--dry-run"], 1) {
                Ok(parsed) => {
                    let Some(id) = parsed.positionals.first() else {
                        return args::usage_error(
                            "missing feed id",
                            "run 'pantry feeds remove --help'",
                            "pantry feeds remove <id> [--dry-run]",
                        );
                    };
                    match feed_service(registry) {
                        Ok(service) => service.remove(id, parsed.has_flag("--dry-run")),
                        Err(err) => {
                            eprintln!("error: {err}");
                            ExitCode::from(1)
                        }
                    }
                }
                Err(message) => args::usage_error(
                    &message,
                    "run 'pantry feeds remove --help'",
                    "pantry feeds remove <id> [--dry-run]",
                ),
            }
        }
        other => {
            let mut message = format!("error: unknown feeds action '{other}'");
            if let Some(suggestion) = args::closest(other, &["audit", "apply", "remove"]) {
                message.push_str(&format!("\nhint: did you mean '{suggestion}'?"));
            }
            eprintln!("{message}");
            eprintln!("hint: run 'pantry feeds --help'");
            eprintln!("usage: pantry feeds <audit|apply|remove>");
            ExitCode::from(2)
        }
    }
}
