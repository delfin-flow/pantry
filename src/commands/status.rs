//! `pantry status` — argument surface over the status service.

use std::process::ExitCode;

use crate::commands::{args, help};
use crate::components::status_service;
use crate::registry::Registry;

pub fn command(registry: &Registry, args: &[String]) -> ExitCode {
    if args::help_requested(args) {
        print!("{}", help::HELP_STATUS);
        return ExitCode::SUCCESS;
    }
    let mut positional_only = false;
    for arg in args {
        if !positional_only && arg == "--" {
            positional_only = true;
            continue;
        }
        return args::usage_error(
            "status takes no arguments",
            "run 'pantry status --help'",
            "pantry status",
        );
    }
    match status_service(registry) {
        Ok(service) => service.run(),
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(1)
        }
    }
}
