//! `pantry audit [--verbose]` — argument surface over the audit service.

use std::process::ExitCode;

use crate::commands::{args, help};
use crate::components::audit_service;
use crate::registry::Registry;

pub fn command(registry: &Registry, args: &[String]) -> ExitCode {
    if args::help_requested(args) {
        print!("{}", help::HELP_AUDIT);
        return ExitCode::SUCCESS;
    }
    let parsed = match args::parse_with(args, &["--verbose"], 0) {
        Ok(parsed) => parsed,
        Err(message) => {
            return args::usage_error(
                &message,
                "run 'pantry audit --help'",
                "pantry audit [--verbose]",
            );
        }
    };
    let service = match audit_service(registry) {
        Ok(service) => service,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };
    match service.run(parsed.has_flag("--verbose")) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(1)
        }
    }
}
