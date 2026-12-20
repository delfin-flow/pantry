//! End-to-end CLI contract tests: drive the built `pantry` binary and assert the
//! promises in `docs/cli.md` — exit codes 0/1/2, stdout vs stderr, self-check
//! suppression, `--` handling, and dry-run side-effect freedom.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_pantry");

const SYNTHETIC_KEY: &str = "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\nxgYEAAAAAAE=\n-----END PGP PUBLIC KEY BLOCK-----\n";
const SYNTHETIC_FP: &str = "BCC1653DA4E4393ADE89C8208E6D399CC45DFE81";
const FEED_ID: &str = "cli-selftest";

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "pantry-cli-{}-{}",
        name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A minimal valid feed definition whose URI cannot collide with the host's apt sources.
fn write_feed(dir: &Path) {
    let feeds = dir.join("feeds");
    fs::create_dir_all(&feeds).unwrap();
    let text = format!(
        "id = \"{FEED_ID}\"\n\
uri = \"https://example.invalid/pantry-cli\"\n\
suites = [\"stable\"]\n\
components = [\"main\"]\n\
archs = [\"amd64\"]\n\
paid = false\n\
fingerprints = [\"{SYNTHETIC_FP}\"]\n\
key = '''\n{SYNTHETIC_KEY}'''\n"
    );
    fs::write(feeds.join(format!("{FEED_ID}.toml")), text).unwrap();
}

fn run(args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut command = Command::new(BIN);
    command.args(args);
    for (key, value) in envs {
        command.env(key, value);
    }
    command.output().unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn version_and_help_are_clean() {
    let out = run(&["--version"], &[]);
    assert!(out.status.success());
    assert_eq!(stdout(&out), format!("pantry {}\n", env!("CARGO_PKG_VERSION")));
    assert_eq!(stderr(&out), "");

    for args in [
        vec!["--help"],
        vec!["status", "--help"],
        vec!["feeds", "--help"],
        vec!["feeds", "audit", "--help"],
        vec!["feeds", "apply", "-h"],
        vec!["feeds", "remove", "--help"],
        vec!["upgrade", "--help"],
        vec!["upgrade", "-h"],
    ] {
        let out = run(&args, &[]);
        assert!(out.status.success(), "{args:?}");
        assert!(!stdout(&out).is_empty(), "{args:?}");
        assert_eq!(stderr(&out), "", "{args:?}");
    }
}

#[test]
fn usage_errors_exit_2_on_stderr_without_self_check() {
    let cases: [(&[&str], &str); 4] = [
        (&["statsu"], "did you mean 'status'?"),
        (&["status", "extra"], "status takes no arguments"),
        (&["feeds", "apply"], "missing feed id"),
        (&["upgrade", "--nope"], "unknown option '--nope'"),
    ];
    for (args, needle) in cases {
        let out = run(args, &[]);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert_eq!(stdout(&out), "", "{args:?}");
        let err = stderr(&out);
        assert!(err.starts_with("error: "), "{args:?}: {err}");
        assert!(err.contains(needle), "{args:?}: {err}");
        assert!(!err.contains("self-check"), "{args:?}: {err}");
    }
}

#[test]
fn feeds_audit_prints_report_on_stdout_and_skips_self_check() {
    let dir = temp_dir("audit");
    write_feed(&dir);
    let feeds = dir.join("feeds");
    let out = run(
        &["feeds", "audit"],
        &[("PANTRY_FEEDS_DIR", feeds.to_str().unwrap())],
    );
    assert!(out.status.success());
    assert!(stdout(&out).contains(&format!("{FEED_ID} — suites stable")));
    assert_eq!(stderr(&out), "");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn feeds_apply_dry_run_writes_nothing_and_marks_dry_run() {
    let dir = temp_dir("apply-dry");
    write_feed(&dir);
    let feeds = dir.join("feeds");
    let backup = dir.join("backup");
    let target = "/etc/apt/sources.list.d/pantry-cli-selftest.sources";
    let existed = Path::new(target).exists();
    let out = run(
        &["feeds", "apply", FEED_ID, "--dry-run"],
        &[
            ("PANTRY_FEEDS_DIR", feeds.to_str().unwrap()),
            ("PANTRY_BACKUP_DIR", backup.to_str().unwrap()),
        ],
    );
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.starts_with(&format!("pantry feeds apply {FEED_ID} (dry-run)\n")));
    assert!(text.contains("Signed-By: /etc/apt/keyrings/pantry-cli-selftest.asc"));
    assert!(!backup.exists(), "dry-run must not create a backup dir");
    if !existed {
        assert!(!Path::new(target).exists(), "dry-run must not write /etc");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn double_dash_ends_option_parsing_and_dry_run_remove_is_side_effect_free() {
    let dir = temp_dir("remove-dry");
    write_feed(&dir);
    let feeds = dir.join("feeds");
    let backup = dir.join("backup");

    let bad = run(
        &["feeds", "remove", "--dry-run", "--bogus"],
        &[("PANTRY_FEEDS_DIR", feeds.to_str().unwrap())],
    );
    assert_eq!(bad.status.code(), Some(2));

    let out = run(
        &["feeds", "remove", "--dry-run", "--", "-selftest"],
        &[
            ("PANTRY_FEEDS_DIR", feeds.to_str().unwrap()),
            ("PANTRY_BACKUP_DIR", backup.to_str().unwrap()),
        ],
    );
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert!(stdout(&out).starts_with("pantry feeds remove -selftest (dry-run)\n"));
    assert!(!backup.exists(), "dry-run must not create a backup dir");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn upgrade_dry_run_keeps_the_feeds_audit_on_stdout() {
    let dir = temp_dir("upgrade-dry");
    write_feed(&dir);
    let feeds = dir.join("feeds");
    let out = run(
        &["upgrade", "--dry-run"],
        &[("PANTRY_FEEDS_DIR", feeds.to_str().unwrap())],
    );
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.starts_with("pantry upgrade (dry-run)"));
    assert!(text.contains(&format!("{FEED_ID} — suites stable")));
    assert!(text.contains("Summary"));
    assert!(!stderr(&out).contains(&format!("{FEED_ID} — suites stable")));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn upgrade_live_keeps_the_feeds_audit_off_stdout() {
    let dir = temp_dir("upgrade-live");
    write_feed(&dir);
    let feeds = dir.join("feeds");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for name in ["soar", "apt-get"] {
        let path = bin.join(name);
        fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let out = run(
        &["upgrade"],
        &[
            ("PANTRY_FEEDS_DIR", feeds.to_str().unwrap()),
            ("PATH", bin.to_str().unwrap()),
        ],
    );
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert_eq!(stdout(&out), "", "live upgrade must not write to stdout");
    let err = stderr(&out);
    assert!(err.contains(&format!("{FEED_ID} — suites stable")));
    assert!(err.contains("result: ok"));
    let _ = fs::remove_dir_all(&dir);
}
