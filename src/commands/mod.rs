//! The thin CLI surface: argument parsing, help texts and dispatch. Business logic
//! lives in the components resolved from the registry.

pub mod args;
pub mod audit;
pub mod config;
pub mod dispatch;
pub mod feeds;
pub mod help;
pub mod profile;
pub mod status;
pub mod upgrade;

pub use dispatch::{dispatch, is_self_check_exempt, print_health_summary};
