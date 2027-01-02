//! Release-channel contract: the only network-touching capability (`curl` behind the
//! facade). Injectable so dry-runs and tests never make a request.

use std::path::Path;

pub trait ReleaseChannel: Send + Sync {
    /// The latest release tag, from the `releases/latest` redirect.
    fn latest_tag(&self) -> Result<String, String>;
    /// Download `url` to `dest` (verifying transport success only; checksums are the
    /// caller's job).
    fn download(&self, url: &str, dest: &Path) -> Result<(), String>;
}
