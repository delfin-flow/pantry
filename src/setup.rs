//! `pantry setup` — make the workstation ready for pantry's channels.
//!
//! One thing is needed on a fresh machine: Soar installs package commands as symlinks in
//! `~/.local/share/soar/bin`, which is not on `PATH` until something adds it (neither the
//! Soar installer nor the desktop does). `pantry setup` appends a guarded block to
//! `~/.profile`; the write is idempotent and the block is marked so it can be removed.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The Soar package bin dir, relative to `$HOME`.
pub const SOAR_BIN_REL: &str = ".local/share/soar/bin";

/// The block appended to `~/.profile` (POSIX sh, guarded so a double source is harmless).
pub const PROFILE_BLOCK: &str = "\n# soar package bin (pantry setup)\ncase \":$PATH:\" in\n  *\":$HOME/.local/share/soar/bin:\"*) ;;\n  *) PATH=\"$HOME/.local/share/soar/bin:$PATH\" ;;\nesac\n";

fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or_else(|| "HOME is not set".to_string())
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
    let Ok(home) = home_dir() else {
        return PathState::Missing;
    };
    let dir = home.join(SOAR_BIN_REL);
    if !dir.is_dir() {
        return PathState::Missing;
    }
    let on_path = std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|entry| entry == dir))
        .unwrap_or(false);
    if on_path {
        PathState::OnPath
    } else {
        PathState::OffPath
    }
}

/// The self-check warning shown when the Soar bin dir exists off `PATH`.
pub fn path_warning() -> Option<String> {
    matches!(path_state(), PathState::OffPath)
        .then(|| format!("PATH — ~/{SOAR_BIN_REL} is not on PATH; run 'pantry setup'"))
}

/// The one-line state `pantry status` reports under `Setup`.
pub fn path_report() -> String {
    match path_state() {
        PathState::Missing => format!("~/{SOAR_BIN_REL} not created yet (no Soar packages)"),
        PathState::OnPath => format!("~/{SOAR_BIN_REL} on PATH"),
        PathState::OffPath => format!("~/{SOAR_BIN_REL} not on PATH — run 'pantry setup'"),
    }
}

enum BlockOutcome {
    Already,
    Added,
    WouldAdd,
}

fn ensure_profile_block(profile: &Path, dry_run: bool) -> Result<BlockOutcome, String> {
    let existing = match fs::read_to_string(profile) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(format!("cannot read {}: {err}", profile.display())),
    };
    if existing.contains(SOAR_BIN_REL) {
        return Ok(BlockOutcome::Already);
    }
    if dry_run {
        return Ok(BlockOutcome::WouldAdd);
    }
    let mut text = String::new();
    if !existing.is_empty() && !existing.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(PROFILE_BLOCK);
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(profile)
        .map_err(|err| format!("cannot open {} for writing: {err}", profile.display()))?;
    file.write_all(text.as_bytes())
        .map_err(|err| format!("cannot write {}: {err}", profile.display()))?;
    Ok(BlockOutcome::Added)
}

/// `pantry setup [--dry-run]`.
pub fn setup(dry_run: bool) -> ExitCode {
    let home = match home_dir() {
        Ok(home) => home,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };
    let profile = home.join(".profile");
    match ensure_profile_block(&profile, dry_run) {
        Ok(BlockOutcome::Already) => {
            println!("setup: ~/.profile already puts ~/{SOAR_BIN_REL} on PATH");
        }
        Ok(BlockOutcome::Added) => {
            println!(
                "setup: appended the PATH block to {}",
                profile.display()
            );
        }
        Ok(BlockOutcome::WouldAdd) => {
            println!("setup (dry-run) — would append to {}:", profile.display());
            print!("{PROFILE_BLOCK}");
            return ExitCode::SUCCESS;
        }
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    }
    if matches!(path_state(), PathState::OffPath) {
        println!(
            "note: this shell's PATH does not include it yet — run: export PATH=\"$HOME/{SOAR_BIN_REL}:$PATH\" (or open a new login shell)"
        );
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pantry-setup-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn profile_block_is_added_once_and_dry_run_writes_nothing() {
        let dir = temp_dir("block");
        let profile = dir.join(".profile");
        fs::write(&profile, "# existing\n").unwrap();

        assert!(matches!(
            ensure_profile_block(&profile, true).unwrap(),
            BlockOutcome::WouldAdd
        ));
        assert_eq!(fs::read_to_string(&profile).unwrap(), "# existing\n");

        assert!(matches!(
            ensure_profile_block(&profile, false).unwrap(),
            BlockOutcome::Added
        ));
        let text = fs::read_to_string(&profile).unwrap();
        assert!(text.starts_with("# existing\n"));
        assert_eq!(text.matches("pantry setup").count(), 1);
        assert!(text.contains("PATH=\"$HOME/.local/share/soar/bin:$PATH\""));

        assert!(matches!(
            ensure_profile_block(&profile, false).unwrap(),
            BlockOutcome::Already
        ));
        assert_eq!(
            fs::read_to_string(&profile).unwrap().matches("pantry setup").count(),
            1
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_profile_and_missing_trailing_newline_are_handled() {
        let dir = temp_dir("newline");
        let profile = dir.join(".profile");
        fs::write(&profile, "export FOO=1").unwrap();
        assert!(matches!(
            ensure_profile_block(&profile, false).unwrap(),
            BlockOutcome::Added
        ));
        let text = fs::read_to_string(&profile).unwrap();
        assert!(text.starts_with("export FOO=1\n\n# soar package bin (pantry setup)\n"));

        let fresh = dir.join("fresh/profile");
        fs::create_dir_all(fresh.parent().unwrap()).unwrap();
        assert!(matches!(
            ensure_profile_block(&fresh, false).unwrap(),
            BlockOutcome::Added
        ));
        assert!(fs::read_to_string(&fresh).unwrap().contains(SOAR_BIN_REL));
        let _ = fs::remove_dir_all(&dir);
    }
}
