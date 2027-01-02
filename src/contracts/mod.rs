//! Contracts: pure trait definitions only — no implementations, no I/O.
//!
//! The external-dependency contracts (`ProcessRunner`, `FileSystem`, `Environment`,
//! `ReleaseChannel`) are the mock seam; the service contracts (`services`) are what the
//! thin CLI surface resolves from the registry.

pub mod env;
pub mod filesystem;
pub mod process;
pub mod release;
pub mod services;
