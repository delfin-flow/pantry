//! `pantry upgrade [--yes] [--dry-run]` — argument surface over the upgrade service.

use std::process::ExitCode;

use crate::commands::{args, help};
use crate::components::upgrade_service;
use crate::domain::upgrade::parse_args;
use crate::registry::Registry;

pub fn command(registry: &Registry, args: &[String]) -> ExitCode {
    if args::help_requested(args) {
        print!("{}", help::HELP_UPGRADE);
        return ExitCode::SUCCESS;
    }
    let opts = match parse_args(args) {
        Ok(opts) => opts,
        Err(message) => {
            return args::usage_error(
                &message,
                "run 'pantry upgrade --help'",
                "pantry upgrade [--yes] [--dry-run]",
            );
        }
    };
    match upgrade_service(registry) {
        Ok(service) => service.run(opts),
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(1)
        }
    }
}
