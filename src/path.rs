//! PATH diagnostics — where the channel bins live and whether they are on `PATH`.
//!
//! The installer (`install.sh`) writes the guarded `~/.profile` blocks; pantry only reports
//! here (`pantry status` and the one-line self-check) whether the directories it delegates to
//! are visible in the current shell.

use std::path::Path;

/// The Soar package bin dir, relative to `$HOME`.
pub const SOAR_BIN_REL: &str = ".local/share/soar/bin";

fn on_path(dir: &Path) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|entry| entry == dir))
        .unwrap_or(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathState {
    /// The Soar package bin dir does not exist yet (Soar has not installed anything).
    Missing,
    OnPath,
    /// The dir exists but is not on `PATH` — commands installed by Soar cannot be found.
    OffPath,
}

pub fn path_state() -> PathState {
    let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else {
        return PathState::Missing;
    };
    let dir = home.join(SOAR_BIN_REL);
    if !dir.is_dir() {
        return PathState::Missing;
    }
    if on_path(&dir) {
        PathState::OnPath
    } else {
        PathState::OffPath
    }
}

/// The self-check warning shown when the Soar bin dir exists off `PATH`.
pub fn path_warning() -> Option<String> {
    matches!(path_state(), PathState::OffPath).then(|| {
        format!(
            "PATH — ~/{SOAR_BIN_REL} is not on PATH; re-run the pantry installer or add it to ~/.profile"
        )
    })
}

/// The one-line state `pantry status` reports under `Setup`.
pub fn path_report() -> String {
    match path_state() {
        PathState::Missing => format!("~/{SOAR_BIN_REL} not created yet (no Soar packages)"),
        PathState::OnPath => format!("~/{SOAR_BIN_REL} on PATH"),
        PathState::OffPath => format!(
            "~/{SOAR_BIN_REL} not on PATH — add it to ~/.profile (the pantry installer does)"
        ),
    }
}

/// The directory the running `pantry` binary lives in, and whether it is on `PATH`.
pub fn bin_report() -> String {
    let Ok(exe) = std::env::current_exe() else {
        return "unknown".to_string();
    };
    let Some(dir) = exe.parent() else {
        return "unknown".to_string();
    };
    if on_path(dir) {
        format!("{} on PATH", dir.display())
    } else {
        format!(
            "{} not on PATH — reinstall with install.sh",
            dir.display()
        )
    }
}
