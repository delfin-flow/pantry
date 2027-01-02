//! Release-channel facade — GitHub release lookup and download through `curl`, executed
//! by the process facade (pantry carries no HTTP/TLS code).

use std::path::Path;
use std::sync::Arc;

use crate::contracts::process::ProcessRunner;
use crate::contracts::release::ReleaseChannel;
use crate::domain::audit::REPO;
use crate::domain::version::parse_tag;

pub struct CurlRelease {
    process: Arc<dyn ProcessRunner>,
}

impl CurlRelease {
    pub fn new(process: Arc<dyn ProcessRunner>) -> Self {
        Self { process }
    }
}

impl ReleaseChannel for CurlRelease {
    fn latest_tag(&self) -> Result<String, String> {
        let url = format!("https://github.com/{REPO}/releases/latest");
        match self.process.capture(
            "curl",
            &[
                "-fsSL",
                "--connect-timeout",
                "5",
                "--max-time",
                "15",
                "-o",
                "/dev/null",
                "-w",
                "%{url_effective}",
                &url,
            ],
        ) {
            crate::contracts::process::CaptureOutcome::Success(out) => {
                parse_tag(&out).ok_or_else(|| "no release tag in the redirect".to_string())
            }
            crate::contracts::process::CaptureOutcome::NotFound => Err("curl not found".into()),
            crate::contracts::process::CaptureOutcome::Failed { detail, .. } => {
                Err(format!("release lookup failed ({detail})"))
            }
        }
    }

    fn download(&self, url: &str, dest: &Path) -> Result<(), String> {
        let dest = dest.display().to_string();
        match self.process.capture(
            "curl",
            &[
                "-fsSL",
                "--connect-timeout",
                "10",
                "--max-time",
                "300",
                "-o",
                &dest,
                url,
            ],
        ) {
            crate::contracts::process::CaptureOutcome::Success(_) => Ok(()),
            crate::contracts::process::CaptureOutcome::NotFound => Err("curl not found".into()),
            crate::contracts::process::CaptureOutcome::Failed { detail, .. } => {
                Err(format!("download failed ({detail})"))
            }
        }
    }
}
