//! pantry entry point — resets SIGPIPE and hands off to `boot`.

mod boot;
mod commands;
mod components;
mod contracts;
mod domain;
mod facades;
mod registry;

use std::process::ExitCode;

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A closed pipe (`pantry status | head -1`) must end the process quietly, not with
/// Rust's ignored-SIGPIPE panic/EPIPE error. Reset SIGPIPE to the default on Unix.
#[cfg(unix)]
fn reset_sigpipe() {
    unsafe extern "C" {
        fn signal(sig: i32, handler: usize) -> usize;
    }
    // SIGPIPE = 13, SIG_DFL = 0 on every Unix target this crate builds for.
    unsafe {
        signal(13, 0);
    }
}

#[cfg(not(unix))]
fn reset_sigpipe() {}

fn main() -> ExitCode {
    reset_sigpipe();
    let args: Vec<String> = std::env::args().skip(1).collect();
    boot::run(&args)
}
