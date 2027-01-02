//! Components: the business logic over the contracts, resolved from the registry.
//!
//! Each component holds the registry and resolves the facades/service contracts it
//! needs; a missing capability is a typed error (the consumer degrades), never a panic.

pub mod audit;
pub mod config;
pub mod feeds;
pub mod profile;
pub mod selfupdate;
pub mod status;
pub mod upgrade;

use std::sync::Arc;

use crate::contracts::env::Environment;
use crate::contracts::filesystem::FileSystem;
use crate::contracts::process::ProcessRunner;
use crate::contracts::release::ReleaseChannel;
use crate::contracts::services::{
    AuditService, ConfigService, FeedService, ProfileService, SelfUpdateService, StatusService,
    UpgradeService,
};
use crate::registry::Registry;

fn resolve<T: Clone + Send + Sync + 'static>(registry: &Registry, what: &str) -> Result<T, String> {
    registry
        .get::<T>()
        .ok_or_else(|| format!("{what} capability is not registered"))
}

pub fn fs(registry: &Registry) -> Result<Arc<dyn FileSystem>, String> {
    resolve(registry, "filesystem")
}

pub fn env(registry: &Registry) -> Result<Arc<dyn Environment>, String> {
    resolve(registry, "environment")
}

pub fn process(registry: &Registry) -> Result<Arc<dyn ProcessRunner>, String> {
    resolve(registry, "process runner")
}

pub fn release(registry: &Registry) -> Result<Arc<dyn ReleaseChannel>, String> {
    resolve(registry, "release channel")
}

pub fn config_service(registry: &Registry) -> Result<Arc<dyn ConfigService>, String> {
    resolve(registry, "config service")
}

pub fn feed_service(registry: &Registry) -> Result<Arc<dyn FeedService>, String> {
    resolve(registry, "feed service")
}

pub fn profile_service(registry: &Registry) -> Result<Arc<dyn ProfileService>, String> {
    resolve(registry, "profile service")
}

pub fn status_service(registry: &Registry) -> Result<Arc<dyn StatusService>, String> {
    resolve(registry, "status service")
}

pub fn audit_service(registry: &Registry) -> Result<Arc<dyn AuditService>, String> {
    resolve(registry, "audit service")
}

pub fn selfupdate_service(registry: &Registry) -> Result<Arc<dyn SelfUpdateService>, String> {
    resolve(registry, "self-update service")
}

pub fn upgrade_service(registry: &Registry) -> Result<Arc<dyn UpgradeService>, String> {
    resolve(registry, "upgrade service")
}
