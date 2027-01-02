//! Pure domain layer: models, parsers and deterministic decision logic.
//!
//! Nothing in this module touches the filesystem, processes, environment or the
//! registry — I/O lives behind the contracts/facades.

pub mod audit;
pub mod config;
pub mod feed;
pub mod json;
pub mod pgp;
pub mod profile;
pub mod toml;
pub mod upgrade;
pub mod version;
