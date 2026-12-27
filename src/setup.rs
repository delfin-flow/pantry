//! `pantry setup` — put the directories pantry's channels install into on `PATH`.
//!
//! Two directories matter: Soar's package bin dir (`~/.local/share/soar/bin`, never added by
//! Soar's own installer) and, when the installer passes `--bin-dir`, the directory the
//! `pantry` binary lives in. Each is one guarded, marked block appended to `~/.profile`;
//! writes are idempotent and the marker lets the uninstaller remove the block again.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The Soar package bin dir, relative to `$HOME`.
pub const SOAR_BIN_REL: &str = ".local/share/soar/bin";

pub const SOAR_MARKER: &str = "# soar package bin (pantry setup)";
pub const BIN_MARKER: &str = "# pantry binary directory (pantry setup)";

fn block(marker: &str, dir_expr: &str) -> String {
    format!(
        "\n{marker}\ncase \":$PATH:\" in\n  *\":{dir_expr}:\"*) ;;\n  *) PATH=\"{dir_expr}:$PATH\" ;;\nesac\n"
    )
}

fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or_else(|| "HOME is not set".to_string())
}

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
    let Ok(home) = home_dir() else {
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
            "{} not on PATH — reinstall with install.sh or run 'pantry setup --bin-dir {}'",
            dir.display(),
            dir.display()
        )
    }
}

/// A directory written into a shell block: `$HOME/...` when it lives under the home dir,
/// the literal path otherwise.
fn dir_expr(dir: &Path, home: &Path) -> String {
    match dir.strip_prefix(home) {
        Ok(rel) if !rel.as_os_str().is_empty() => format!("$HOME/{}", rel.display()),
        _ => dir.display().to_string(),
    }
}

enum BlockOutcome {
    Already,
    Added,
    WouldAdd,
}

fn ensure_block(
    profile: &Path,
    marker: &str,
    dir_expr: &str,
    dry_run: bool,
) -> Result<BlockOutcome, String> {
    let existing = match fs::read_to_string(profile) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(format!("cannot read {}: {err}", profile.display())),
    };
    if existing.contains(marker) {
        return Ok(BlockOutcome::Already);
    }
    if dry_run {
        return Ok(BlockOutcome::WouldAdd);
    }
    let mut text = String::new();
    if !existing.is_empty() && !existing.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&block(marker, dir_expr));
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(profile)
        .map_err(|err| format!("cannot open {} for writing: {err}", profile.display()))?;
    file.write_all(text.as_bytes())
        .map_err(|err| format!("cannot write {}: {err}", profile.display()))?;
    Ok(BlockOutcome::Added)
}

fn report(outcome: BlockOutcome, profile: &Path, marker: &str, dir_expr: &str) {
    match outcome {
        BlockOutcome::Already => {
            println!(
                "setup: {} already puts {dir_expr} on PATH",
                profile.display()
            );
        }
        BlockOutcome::Added => {
            println!("setup: appended {dir_expr} to PATH in {}", profile.display());
        }
        BlockOutcome::WouldAdd => {
            println!(
                "setup (dry-run) — would append to {}:",
                profile.display()
            );
            print!("{}", block(marker, dir_expr));
        }
    }
}

/// `pantry setup [--dry-run] [--bin-dir <dir>]`.
pub fn setup(dry_run: bool, bin_dir: Option<&Path>) -> ExitCode {
    let home = match home_dir() {
        Ok(home) => home,
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    };
    let profile = home.join(".profile");

    let soar_expr = format!("$HOME/{SOAR_BIN_REL}");
    match ensure_block(&profile, SOAR_MARKER, &soar_expr, dry_run) {
        Ok(outcome) => report(outcome, &profile, SOAR_MARKER, &soar_expr),
        Err(err) => {
            eprintln!("error: {err}");
            return ExitCode::from(1);
        }
    }

    if let Some(dir) = bin_dir {
        if on_path(dir) {
            println!("setup: {} is already on PATH", dir.display());
        } else {
            let expr = dir_expr(dir, &home);
            match ensure_block(&profile, BIN_MARKER, &expr, dry_run) {
                Ok(outcome) => report(outcome, &profile, BIN_MARKER, &expr),
                Err(err) => {
                    eprintln!("error: {err}");
                    return ExitCode::from(1);
                }
            }
        }
    }

    if !dry_run && matches!(path_state(), PathState::OffPath) {
        println!(
            "note: this shell's PATH does not include ~/{SOAR_BIN_REL} yet — run: export PATH=\"$HOME/{SOAR_BIN_REL}:$PATH\" (or open a new login shell)"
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
    fn block_is_added_once_and_dry_run_writes_nothing() {
        let dir = temp_dir("block");
        let profile = dir.join(".profile");
        fs::write(&profile, "# existing\n").unwrap();

        assert!(matches!(
            ensure_block(&profile, SOAR_MARKER, "$HOME/.local/share/soar/bin", true).unwrap(),
            BlockOutcome::WouldAdd
        ));
        assert_eq!(fs::read_to_string(&profile).unwrap(), "# existing\n");

        assert!(matches!(
            ensure_block(&profile, SOAR_MARKER, "$HOME/.local/share/soar/bin", false).unwrap(),
            BlockOutcome::Added
        ));
        let text = fs::read_to_string(&profile).unwrap();
        assert!(text.starts_with("# existing\n"));
        assert_eq!(text.matches(SOAR_MARKER).count(), 1);
        assert!(text.contains("PATH=\"$HOME/.local/share/soar/bin:$PATH\""));

        assert!(matches!(
            ensure_block(&profile, SOAR_MARKER, "$HOME/.local/share/soar/bin", false).unwrap(),
            BlockOutcome::Already
        ));
        assert_eq!(
            fs::read_to_string(&profile).unwrap().matches(SOAR_MARKER).count(),
            1
        );

        // A second block (the binary dir) is independent of the first.
        assert!(matches!(
            ensure_block(&profile, BIN_MARKER, "$HOME/.local/bin", false).unwrap(),
            BlockOutcome::Added
        ));
        let text = fs::read_to_string(&profile).unwrap();
        assert_eq!(text.matches(BIN_MARKER).count(), 1);
        assert_eq!(text.matches(SOAR_MARKER).count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_profile_and_missing_trailing_newline_are_handled() {
        let dir = temp_dir("newline");
        let profile = dir.join(".profile");
        fs::write(&profile, "export FOO=1").unwrap();
        assert!(matches!(
            ensure_block(&profile, SOAR_MARKER, "$HOME/x", false).unwrap(),
            BlockOutcome::Added
        ));
        let text = fs::read_to_string(&profile).unwrap();
        assert!(text.starts_with("export FOO=1\n\n# soar package bin (pantry setup)\n"));

        let fresh = dir.join("fresh/profile");
        fs::create_dir_all(fresh.parent().unwrap()).unwrap();
        assert!(matches!(
            ensure_block(&fresh, SOAR_MARKER, "$HOME/x", false).unwrap(),
            BlockOutcome::Added
        ));
        assert!(fs::read_to_string(&fresh).unwrap().contains("# soar package bin"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dir_expr_is_home_relative_only_inside_home() {
        let home = Path::new("/home/demo");
        assert_eq!(
            dir_expr(Path::new("/home/demo/.local/bin"), home),
            "$HOME/.local/bin"
        );
        assert_eq!(dir_expr(Path::new("/opt/pantry/bin"), home), "/opt/pantry/bin");
    }
}
