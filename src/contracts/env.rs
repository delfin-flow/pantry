//! Environment contract: environment variables, well-known directories, the running
//! executable, the architecture and the clock.

use std::ffi::OsString;
use std::path::PathBuf;

pub trait Environment: Send + Sync {
    fn var(&self, key: &str) -> Option<String>;
    fn var_os(&self, key: &str) -> Option<OsString>;
    /// `$HOME` when set and non-empty.
    fn home(&self) -> Option<PathBuf>;
    /// `$XDG_CONFIG_HOME` when set and non-empty, else `$HOME/.config`.
    fn config_home(&self) -> Option<PathBuf>;
    fn current_dir(&self) -> Option<PathBuf>;
    fn current_exe(&self) -> Option<PathBuf>;
    /// The target architecture (`x86_64`, `aarch64`, …).
    fn arch(&self) -> &'static str;
    /// Seconds since the Unix epoch (backup stamping).
    fn now_unix_secs(&self) -> u64;
}
