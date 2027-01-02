//! `pantry config <test|fresh|open>` — argument surface over the config service.
//! Write/create notices go to stderr (CLI-first §5, AR-34); the `config test` report and
//! the printed path stay on stdout.

use std::process::ExitCode;

use crate::commands::{args, help};
use crate::components::config_service;
use crate::contracts::services::{FreshOutcome, OpenOutcome};
use crate::registry::Registry;

pub fn command(registry: &Registry, args: &[String]) -> ExitCode {
    let (action, rest, literal) = args::split_action(args);
    let Some(action) = action else {
        return args::usage_error(
            "missing config action",
            "run 'pantry config --help'",
            "pantry config <test|fresh|open>",
        );
    };
    if !literal && matches!(action, "help" | "--help" | "-h") {
        print!("{}", help::HELP_CONFIG);
        return ExitCode::SUCCESS;
    }
    if args::help_requested(rest) {
        print!("{}", help::HELP_CONFIG);
        return ExitCode::SUCCESS;
    }
    let service = match config_service(registry) {
        Ok(service) => service,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };

    match action {
        "test" => {
            if let Err(message) = args::parse_with(rest, &[], 0) {
                return args::usage_error(
                    &message,
                    "run 'pantry config --help'",
                    "pantry config test",
                );
            }
            let Some(path) = service.path() else {
                eprintln!("error: HOME and XDG_CONFIG_HOME are unset");
                return ExitCode::from(1);
            };
            match service.load() {
                Ok(config) => {
                    if service.exists(&path) {
                        println!(
                            "config ok: {} ({} ignored, {} pin(s), {} channel(s), {} profile(s))",
                            path.display(),
                            config.ignore.len(),
                            config.pins.len(),
                            config.channels.len(),
                            config.active_profiles.len()
                        );
                    } else {
                        println!("config ok: no file at {} (defaults)", path.display());
                    }
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    eprintln!("hint: run 'pantry config fresh' to write the example config, or 'pantry config open' to edit it");
                    ExitCode::from(1)
                }
            }
        }
        "fresh" => {
            let parsed = match args::parse_with(rest, &["--force"], 0) {
                Ok(parsed) => parsed,
                Err(message) => {
                    return args::usage_error(
                        &message,
                        "run 'pantry config --help'",
                        "pantry config fresh [--force]",
                    );
                }
            };
            let Some(path) = service.path() else {
                eprintln!("error: HOME and XDG_CONFIG_HOME are unset");
                return ExitCode::from(1);
            };
            match service.write_fresh(&path, parsed.has_flag("--force")) {
                Ok(FreshOutcome::Written) => {
                    eprintln!("config: wrote {}", path.display());
                    ExitCode::SUCCESS
                }
                Ok(FreshOutcome::Replaced { backup }) => {
                    eprintln!(
                        "config: wrote {} (old file kept as {})",
                        path.display(),
                        backup.display()
                    );
                    ExitCode::SUCCESS
                }
                Ok(FreshOutcome::Exists) => {
                    eprintln!("error: {} already exists", path.display());
                    eprintln!("hint: run 'pantry config fresh --force' to replace it (the old file is kept as .bak), or 'pantry config open' to edit it");
                    ExitCode::from(1)
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::from(1)
                }
            }
        }
        "open" => {
            if let Err(message) = args::parse_with(rest, &[], 0) {
                return args::usage_error(
                    &message,
                    "run 'pantry config --help'",
                    "pantry config open",
                );
            }
            let Some(path) = service.path() else {
                eprintln!("error: HOME and XDG_CONFIG_HOME are unset");
                return ExitCode::from(1);
            };
            match service.open(&path) {
                OpenOutcome::Done { created, success } => {
                    if created {
                        eprintln!("config: created {}", path.display());
                    }
                    if success {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::from(1)
                    }
                }
                OpenOutcome::PathOnly { created } => {
                    if created {
                        eprintln!("config: created {}", path.display());
                    }
                    println!("config: {}", path.display());
                    ExitCode::SUCCESS
                }
                OpenOutcome::Failed(err) => {
                    eprintln!("error: {err}");
                    ExitCode::from(1)
                }
            }
        }
        other => {
            eprintln!("error: unknown config action '{other}'");
            eprintln!("hint: run 'pantry config --help'");
            eprintln!("usage: pantry config <test|fresh|open>");
            ExitCode::from(2)
        }
    }
}
