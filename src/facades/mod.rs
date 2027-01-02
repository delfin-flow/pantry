//! Facades: the only implementations that touch the outside world (processes,
//! filesystem, environment, network via `curl`).

pub mod env;
pub mod filesystem;
pub mod process;
pub mod release;
