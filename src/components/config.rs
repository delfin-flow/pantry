//! Config component: `~/.config/pantry/config.toml` loading, the example writer and the
//! editor launcher, over the filesystem/environment/process contracts.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::components::{env, fs, process};
use crate::contracts::services::{ConfigService, FreshOutcome, OpenOutcome};
use crate::domain::config::{self, Config};
use crate::registry::Registry;

pub struct ConfigComponent {
    registry: Arc<Registry>,
}

impl ConfigComponent {
    pub fn new(registry: Arc<Registry>) -> Self {
        Self { registry }
    }
}

/// Choose a backup path for `path` that never clobbers an existing backup:
/// `<path>.bak`, then `<path>.bak.1`, `.bak.2`, …
fn next_backup_path(path: &Path, exists: &dyn Fn(&Path) -> bool) -> PathBuf {
    let base = PathBuf::from(format!("{}.bak", path.display()));
    if !exists(&base) {
        return base;
    }
    for index in 1u32.. {
        let candidate = PathBuf::from(format!("{}.bak.{index}", path.display()));
        if !exists(&candidate) {
            return candidate;
        }
    }
    base
}

impl ConfigService for ConfigComponent {
    fn load(&self) -> Result<Config, String> {
        let env = env(&self.registry)?;
        let fs = fs(&self.registry)?;
        let Some(path) = config_path(&env) else {
            return Ok(Config::default());
        };
        let text = match fs.read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
            Err(err) => return Err(format!("cannot read {}: {err}", path.display())),
        };
        config::parse(&text).map_err(|err| format!("{}: {err}", path.display()))
    }

    fn path(&self) -> Option<PathBuf> {
        let env = env(&self.registry).ok()?;
        config_path(&env)
    }

    fn exists(&self, path: &Path) -> bool {
        fs(&self.registry).is_ok_and(|fs| fs.exists(path))
    }

    fn write_fresh(&self, path: &Path, force: bool) -> Result<FreshOutcome, String> {
        let fs = fs(&self.registry)?;
        if let Some(parent) = path.parent() {
            fs.create_dir_all(parent)
                .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
        }
        let existed = fs.exists(path);
        if existed && !force {
            return Ok(FreshOutcome::Exists);
        }
        let mut backup: Option<PathBuf> = None;
        if existed {
            let target = next_backup_path(path, &|candidate| fs.exists(candidate));
            fs.copy(path, &target).map_err(|err| {
                format!(
                    "cannot back up {} to {}: {err}",
                    path.display(),
                    target.display()
                )
            })?;
            backup = Some(target);
        }
        fs.write(path, config::TEMPLATE.as_bytes())
            .map_err(|err| format!("cannot write {}: {err}", path.display()))?;
        Ok(match backup {
            Some(backup) => FreshOutcome::Replaced { backup },
            None => FreshOutcome::Written,
        })
    }

    fn open(&self, path: &Path) -> OpenOutcome {
        let (Ok(env), Ok(fs), Ok(process)) = (
            env(&self.registry),
            fs(&self.registry),
            process(&self.registry),
        ) else {
            return OpenOutcome::Failed("capabilities unavailable".into());
        };
        let mut created = false;
        if !fs.exists(path) {
            match self.write_fresh(path, false) {
                Ok(_) => created = true,
                Err(err) => return OpenOutcome::Failed(err),
            }
        }
        let editor = env
            .var("VISUAL")
            .filter(|v| !v.trim().is_empty())
            .or_else(|| env.var("EDITOR").filter(|v| !v.trim().is_empty()));
        if let Some(editor) = editor {
            let mut parts = editor.split_whitespace();
            let program = parts.next().unwrap_or("vi");
            let mut args: Vec<&str> = parts.collect();
            let path_str = path.display().to_string();
            args.push(&path_str);
            return match process.run_inherit(program, &args) {
                crate::contracts::process::RunOutcome::Exited { success, .. } => {
                    OpenOutcome::Done { created, success }
                }
                crate::contracts::process::RunOutcome::NotFound => {
                    OpenOutcome::Failed(format!("cannot run editor '{editor}': command not found"))
                }
                crate::contracts::process::RunOutcome::Error(err) => {
                    OpenOutcome::Failed(format!("cannot run editor '{editor}': {err}"))
                }
            };
        }
        let path_str = path.display().to_string();
        match process.run_inherit("xdg-open", &[&path_str]) {
            crate::contracts::process::RunOutcome::Exited { success: true, .. } => {
                OpenOutcome::Done {
                    created,
                    success: true,
                }
            }
            _ => OpenOutcome::PathOnly { created },
        }
    }
}

fn config_path(env: &Arc<dyn crate::contracts::env::Environment>) -> Option<PathBuf> {
    env.config_home()
        .map(|dir| dir.join("pantry").join("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::filesystem::FileSystem;
    use crate::facades::filesystem::StdFilesystem;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pantry-config-test-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn component() -> ConfigComponent {
        let registry = Arc::new(Registry::new());
        registry
            .register::<Arc<dyn crate::contracts::filesystem::FileSystem>>(Arc::new(StdFilesystem));
        registry.register::<Arc<dyn crate::contracts::env::Environment>>(Arc::new(
            crate::facades::env::StdEnvironment,
        ));
        registry.register::<Arc<dyn crate::contracts::process::ProcessRunner>>(Arc::new(
            crate::facades::process::StdProcess,
        ));
        ConfigComponent::new(registry)
    }

    #[test]
    fn fresh_writes_the_example_and_refuses_to_clobber() {
        let dir = temp_dir("fresh");
        let path = dir.join("pantry/config.toml");
        let component = component();

        assert!(matches!(
            component.write_fresh(&path, false).unwrap(),
            FreshOutcome::Written
        ));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            config::parse(&text).is_ok(),
            "the example config must parse"
        );
        assert!(text.contains("pantry config test"));
        assert!(text.contains("[audit]"));
        assert!(text.contains("[pin]"));

        std::fs::write(&path, "[audit]\nignore = [\"x\"]\n").unwrap();
        assert!(matches!(
            component.write_fresh(&path, false).unwrap(),
            FreshOutcome::Exists
        ));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[audit]\nignore = [\"x\"]\n"
        );

        // first --force keeps the original as .bak
        assert!(matches!(
            component.write_fresh(&path, true).unwrap(),
            FreshOutcome::Replaced { .. }
        ));
        assert!(std::fs::read_to_string(format!("{}.bak", path.display()))
            .unwrap()
            .contains("ignore = [\"x\"]"));

        // a second --force must not clobber the first backup (AR-36)
        std::fs::write(&path, "[audit]\nignore = [\"y\"]\n").unwrap();
        let outcome = component.write_fresh(&path, true).unwrap();
        let FreshOutcome::Replaced { backup } = outcome else {
            panic!("expected Replaced");
        };
        assert!(
            backup.ends_with("config.toml.bak.1"),
            "{}",
            backup.display()
        );
        assert!(std::fs::read_to_string(format!("{}.bak", path.display()))
            .unwrap()
            .contains("ignore = [\"x\"]"));
        assert!(std::fs::read_to_string(&backup)
            .unwrap()
            .contains("ignore = [\"y\"]"));
        assert!(config::parse(&std::fs::read_to_string(&path).unwrap()).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_path_skips_existing_candidates() {
        let path = Path::new("/x/config.toml");
        let existing = ["/x/config.toml.bak", "/x/config.toml.bak.1"];
        let chosen = next_backup_path(path, &|candidate| {
            let text = candidate.display().to_string();
            existing.contains(&text.as_str())
        });
        assert_eq!(chosen, PathBuf::from("/x/config.toml.bak.2"));
        let chosen = next_backup_path(path, &|_| false);
        assert_eq!(chosen, PathBuf::from("/x/config.toml.bak"));
        let _ = StdFilesystem.read_to_string(Path::new("/definitely/absent"));
    }
}
