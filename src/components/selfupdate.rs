//! Self-update component: checks the latest release through the release contract,
//! verifies the asset's sha256 in-process and replaces the running binary. The dry-run
//! is a pure plan — it makes no network request (AR-39).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::components::{env, fs, release};
use crate::contracts::env::Environment;
use crate::contracts::filesystem::FileSystem;
use crate::contracts::release::ReleaseChannel;
use crate::contracts::services::SelfUpdateService;
use crate::domain::audit::REPO;
use crate::domain::version::{
    asset_name, cargo_install_command, is_cargo_managed, is_newer, parse_checksum, sha256_hex,
    SelfOutcome,
};
use crate::registry::Registry;

pub struct SelfUpdateComponent {
    registry: Arc<Registry>,
}

impl SelfUpdateComponent {
    pub fn new(registry: Arc<Registry>) -> Self {
        Self { registry }
    }
}

fn cargo_bin_dirs(env: &dyn Environment) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(root) = env.var_os("CARGO_INSTALL_ROOT") {
        dirs.push(PathBuf::from(root).join("bin"));
    }
    if let Some(home) = env.var_os("CARGO_HOME") {
        dirs.push(PathBuf::from(home).join("bin"));
    }
    if let Some(home) = env.home() {
        dirs.push(home.join(".cargo").join("bin"));
    }
    dirs
}

fn replace_self(
    fs: &dyn FileSystem,
    release: &dyn ReleaseChannel,
    exe: &Path,
    asset: &str,
    tag: &str,
) -> Result<(), String> {
    let dir = exe
        .parent()
        .ok_or_else(|| "the running binary has no parent directory".to_string())?
        .to_path_buf();
    let base = format!("https://github.com/{REPO}/releases/download/{tag}");
    let staging = dir.join(format!(".pantry-update-{}", std::process::id()));
    let checksum_file = dir.join(format!(".pantry-update-{}.sha256", std::process::id()));

    let result = (|| -> Result<(), String> {
        release.download(&format!("{base}/{asset}"), &staging)?;
        release.download(&format!("{base}/{asset}.sha256"), &checksum_file)?;
        let text = fs
            .read_to_string(&checksum_file)
            .map_err(|err| format!("cannot read the checksum file: {err}"))?;
        let expected =
            parse_checksum(&text).ok_or_else(|| "malformed .sha256 asset".to_string())?;
        let bytes = fs
            .read(&staging)
            .map_err(|err| format!("cannot read the download: {err}"))?;
        let actual = sha256_hex(&bytes);
        if actual != expected {
            return Err(format!(
                "sha256 mismatch (got {actual}, expected {expected})"
            ));
        }
        fs.set_mode(&staging, 0o755)
            .map_err(|err| format!("cannot chmod the download: {err}"))?;
        fs.rename(&staging, exe).map_err(|err| {
            format!(
                "cannot replace {}: {err} (installed in a directory you may not write — reinstall with sudo or the installer)",
                exe.display()
            )
        })
    })();

    if result.is_err() {
        let _ = fs.remove_file(&staging);
        let _ = fs.remove_file(&checksum_file);
    } else {
        let _ = fs.remove_file(&checksum_file);
    }
    result
}

impl SelfUpdateService for SelfUpdateComponent {
    fn run(&self, dry_run: bool, say: &dyn Fn(String)) -> SelfOutcome {
        let current = crate::VERSION.to_string();
        let (Ok(env), Ok(fs), Ok(release)) = (
            env(&self.registry),
            fs(&self.registry),
            release(&self.registry),
        ) else {
            say("  capability unavailable".to_string());
            return SelfOutcome::Skipped("capability unavailable".into());
        };
        let asset = asset_name(env.arch());
        if dry_run {
            // A dry-run is a plan: no redirect lookup, no request.
            say(format!("  current v{current}"));
            say(format!(
                "  would check the latest release and update if newer — asset {asset} (dry-run: no network)"
            ));
            return SelfOutcome::Planned { current };
        }
        let latest = match release.latest_tag() {
            Ok(tag) => tag,
            Err(err) => {
                say(format!("  {err}"));
                return SelfOutcome::Skipped(err);
            }
        };
        if !is_newer(&latest, &current) {
            say(format!(
                "  current v{current} · latest {latest} — up to date"
            ));
            return SelfOutcome::UpToDate(latest);
        }
        // A cargo-installed binary is owned by cargo: replacing it with a static release
        // asset would desync `~/.cargo/.crates.toml`. Point at the cargo command instead.
        if let Some(exe) = env.current_exe() {
            if is_cargo_managed(&exe, &cargo_bin_dirs(&*env)) {
                let hint = cargo_install_command();
                say(format!("  current v{current} · latest {latest}"));
                say("  installed via cargo — not self-replacing".to_string());
                say(format!("  update with: {hint}"));
                return SelfOutcome::Skipped(format!("cargo-managed; run `{hint}`"));
            }
        }
        let Some(exe) = env.current_exe() else {
            say("  cannot find the running binary".to_string());
            return SelfOutcome::Failed("cannot find the running binary".into());
        };
        let url = format!("https://github.com/{REPO}/releases/download/{latest}/{asset}");
        say(format!("  current v{current} · latest {latest}"));
        say(format!("  downloading {url}"));
        match replace_self(&*fs, &*release, &exe, &asset, &latest) {
            Ok(()) => {
                say(format!("  result: updated to {latest}"));
                SelfOutcome::Updated {
                    from: current,
                    to: latest,
                }
            }
            Err(err) => {
                say(format!("  result: FAILED ({err})"));
                SelfOutcome::Failed(err)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::version::sha256_hex;

    struct NoNetwork;
    impl ReleaseChannel for NoNetwork {
        fn latest_tag(&self) -> Result<String, String> {
            Err("network must not be called".into())
        }
        fn download(&self, _url: &str, _dest: &Path) -> Result<(), String> {
            Err("network must not be called".into())
        }
    }

    #[test]
    fn dry_run_makes_no_network_request_and_plans() {
        let registry = Arc::new(Registry::new());
        registry.register::<Arc<dyn crate::contracts::env::Environment>>(Arc::new(
            crate::facades::env::StdEnvironment,
        ));
        registry
            .register::<Arc<dyn FileSystem>>(Arc::new(crate::facades::filesystem::StdFilesystem));
        registry.register::<Arc<dyn ReleaseChannel>>(Arc::new(NoNetwork));
        let component = SelfUpdateComponent::new(registry);
        let lines = std::cell::RefCell::new(Vec::new());
        let outcome = component.run(true, &|line| lines.borrow_mut().push(line));
        let lines = lines.into_inner();
        assert!(matches!(outcome, SelfOutcome::Planned { .. }));
        assert!(!lines
            .iter()
            .any(|line| line.contains("network must not be called")));
        assert!(lines
            .iter()
            .any(|line| line.contains("dry-run: no network")));
    }

    #[test]
    fn failed_release_lookup_is_skipped_not_fatal() {
        let registry = Arc::new(Registry::new());
        registry.register::<Arc<dyn crate::contracts::env::Environment>>(Arc::new(
            crate::facades::env::StdEnvironment,
        ));
        registry
            .register::<Arc<dyn FileSystem>>(Arc::new(crate::facades::filesystem::StdFilesystem));
        registry.register::<Arc<dyn ReleaseChannel>>(Arc::new(NoNetwork));
        let component = SelfUpdateComponent::new(registry);
        let outcome = component.run(false, &|_| {});
        assert!(matches!(outcome, SelfOutcome::Skipped(_)));
        assert!(!outcome.failed());
        let _ = sha256_hex(b"");
    }
}
