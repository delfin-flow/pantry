//! Service contracts: the capabilities the thin CLI surface resolves from the registry.
//! Components implement these; commands depend only on the trait objects.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::domain::config::Config;
use crate::domain::feed::FeedDef;
use crate::domain::profile::{PinStatus, Policy, Profile};
use crate::domain::upgrade::UpgradeArgs;
use crate::domain::version::SelfOutcome;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FreshOutcome {
    Written,
    /// Replaced under `--force`; the previous file was kept at this non-clobbering path.
    Replaced {
        backup: PathBuf,
    },
    Exists,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenOutcome {
    /// Editor/launcher ran (or the path was printed); `created` says whether the example
    /// config was written first.
    Done {
        created: bool,
        success: bool,
    },
    /// No editor available: the caller prints the path.
    PathOnly {
        created: bool,
    },
    Failed(String),
}

/// A discovered profile set: the profiles plus any installed-id conflicts and local
/// shadowing notes (decision 0022).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileSet {
    pub profiles: Vec<Profile>,
    /// Human-readable conflict/shadow notes (duplicate installed ids, different version).
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelChecks {
    pub lines: Vec<String>,
    /// True when every required Soar repo and pantry feed exists.
    pub satisfied: bool,
}

pub trait ConfigService: Send + Sync {
    fn load(&self) -> Result<Config, String>;
    fn path(&self) -> Option<PathBuf>;
    fn exists(&self, path: &Path) -> bool;
    fn write_fresh(&self, path: &Path, force: bool) -> Result<FreshOutcome, String>;
    fn open(&self, path: &Path) -> OpenOutcome;
}

pub trait FeedService: Send + Sync {
    fn load_definitions(&self) -> Result<Vec<FeedDef>, String>;
    fn audit_report(&self) -> Result<String, String>;
    fn health_warnings(&self) -> Vec<String>;
    fn unmanaged_source_names(&self) -> Result<Vec<String>, String>;
    fn apply(&self, id: &str, dry_run: bool, allow_paid: bool) -> ExitCode;
    fn remove(&self, id: &str, dry_run: bool) -> ExitCode;
}

pub trait ProfileService: Send + Sync {
    fn load_all(&self) -> Result<ProfileSet, String>;
    fn local_profiles_dir(&self) -> Option<PathBuf>;
    fn effective(&self, config: &Config) -> Result<Policy, String>;
    fn evaluate(&self, pins: &[(String, String)], policy: &Policy) -> Vec<PinStatus>;
    fn channel_checks(&self, profile: &Profile) -> ChannelChecks;
    fn apply(&self, id: &str, config: &Config, dry_run: bool) -> ExitCode;
}

pub trait AuditService: Send + Sync {
    fn run(&self, verbose: bool) -> Result<(), String>;
}

pub trait StatusService: Send + Sync {
    fn run(&self) -> ExitCode;
    fn path_warning(&self) -> Option<String>;
}

pub trait SelfUpdateService: Send + Sync {
    fn run(&self, dry_run: bool, say: &dyn Fn(String)) -> SelfOutcome;
}

pub trait UpgradeService: Send + Sync {
    fn run(&self, opts: UpgradeArgs) -> ExitCode;
}
