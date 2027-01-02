//! End-to-end CLI contract tests: drive the built `pantry` binary and assert the
//! promises in `docs/cli.md` — exit codes 0/1/2, stdout vs stderr, self-check
//! suppression, `--` handling, and dry-run side-effect freedom.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_pantry");

const SYNTHETIC_KEY: &str =
    "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\nxgYEAAAAAAE=\n-----END PGP PUBLIC KEY BLOCK-----\n";
const SYNTHETIC_FP: &str = "BCC1653DA4E4393ADE89C8208E6D399CC45DFE81";
const FEED_ID: &str = "cli-selftest";

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pantry-cli-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A minimal valid feed definition whose URI cannot collide with the host's apt sources.
fn write_feed(dir: &Path) {
    write_feed_with_id(dir, FEED_ID);
}

fn write_feed_with_id(dir: &Path, id: &str) {
    let feeds = dir.join("feeds");
    fs::create_dir_all(&feeds).unwrap();
    let text = format!(
        "id = \"{id}\"\n\
uri = \"https://example.invalid/pantry-cli\"\n\
suites = [\"stable\"]\n\
components = [\"main\"]\n\
archs = [\"amd64\"]\n\
paid = false\n\
fingerprints = [\"{SYNTHETIC_FP}\"]\n\
key = '''\n{SYNTHETIC_KEY}'''\n"
    );
    fs::write(feeds.join(format!("{id}.toml")), text).unwrap();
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
    assert_eq!(
        stdout(&out),
        format!("pantry {}\n", env!("CARGO_PKG_VERSION"))
    );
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
        vec!["upgrade", "--yes", "--help"],
        vec!["status", "--help", "extra"],
        vec!["feeds", "help"],
        vec!["feeds", "apply", FEED_ID, "--help"],
        vec!["feeds", "audit", "--help", "extra"],
    ] {
        let out = run(&args, &[]);
        assert!(out.status.success(), "{args:?}");
        assert!(!stdout(&out).is_empty(), "{args:?}");
        assert_eq!(stderr(&out), "", "{args:?}");
    }
}

#[test]
fn usage_errors_exit_2_on_stderr_without_self_check() {
    let cases: &[(&[&str], &str)] = &[
        (&["statsu"], "did you mean 'status'?"),
        (&["status", "extra"], "status takes no arguments"),
        (&["status", "--", "extra"], "status takes no arguments"),
        (&["feeds"], "missing feeds action"),
        (
            &["feeds", "audit", "extra"],
            "feeds audit takes no arguments",
        ),
        (&["feeds", "apply"], "missing feed id"),
        (&["feeds", "remove"], "missing feed id"),
        (&["feeds", "apply", "a", "b"], "unexpected argument 'b'"),
        (&["feeds", "bogus"], "unknown feeds action"),
        (
            &["feeds", "apply", "bad/id", "--dry-run"],
            "invalid feed id",
        ),
        (
            &["feeds", "remove", "bad/id", "--dry-run"],
            "invalid feed id",
        ),
        (&["upgrade", "--nope"], "unknown option '--nope'"),
        (&["upgrade", "extra"], "unexpected argument 'extra'"),
        (&["upgrade", "--", "--yes"], "unexpected argument '--yes'"),
    ];
    for (args, needle) in cases {
        let out = run(args, &[]);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert_eq!(stdout(&out), "", "{args:?}");
        let err = stderr(&out);
        assert!(err.starts_with("error: "), "{args:?}: {err}");
        assert!(err.contains(needle), "{args:?}: {err}");
        let hint_at = err
            .find("hint: ")
            .unwrap_or_else(|| panic!("{args:?}: {err}"));
        let usage_at = err
            .find("usage: ")
            .unwrap_or_else(|| panic!("{args:?}: {err}"));
        assert!(hint_at < usage_at, "{args:?}: {err}");
        assert!(!err.contains("self-check"), "{args:?}: {err}");
    }
}

#[test]
fn feed_id_errors_distinguish_format_from_lookup() {
    let dir = temp_dir("feed-id-errors");
    write_feed(&dir);
    let feeds = dir.join("feeds");
    let envs = [("PANTRY_FEEDS_DIR", feeds.to_str().unwrap())];

    for args in [
        vec!["feeds", "apply", "bad/id", "--dry-run"],
        vec!["feeds", "remove", "bad/id", "--dry-run"],
    ] {
        let out = run(&args, &envs);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
        assert!(stderr(&out).contains("invalid feed id"), "{args:?}");
    }

    for args in [
        vec!["feeds", "apply", "no-such-feed", "--dry-run"],
        vec!["feeds", "remove", "no-such-feed", "--dry-run"],
    ] {
        let out = run(&args, &envs);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", stderr(&out));
        assert!(
            stderr(&out).contains("unknown feed 'no-such-feed'"),
            "{args:?}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn broken_feed_registry_makes_audit_exit_1() {
    let dir = temp_dir("audit-broken");
    let feeds = dir.join("feeds");
    fs::create_dir_all(&feeds).unwrap();
    fs::write(feeds.join("broken.toml"), "id = \"broken\"\n").unwrap();
    let out = run(
        &["feeds", "audit"],
        &[("PANTRY_FEEDS_DIR", feeds.to_str().unwrap())],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(stdout(&out), "");
    assert!(stderr(&out).starts_with("error: "), "{}", stderr(&out));
    let _ = fs::remove_dir_all(&dir);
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
    assert!(stdout(&out).contains(&format!("{FEED_ID}  absent  —")));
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
    write_feed_with_id(&dir, "-selftest");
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
fn double_dash_is_accepted_across_commands_and_actions() {
    let dir = temp_dir("double-dash");
    write_feed(&dir);
    let feeds = dir.join("feeds");
    let envs = [("PANTRY_FEEDS_DIR", feeds.to_str().unwrap())];

    let status = run(&["status", "--"], &[]);
    assert_ne!(status.status.code(), Some(2), "stderr: {}", stderr(&status));

    let audit = run(&["feeds", "audit", "--"], &envs);
    assert!(audit.status.success(), "stderr: {}", stderr(&audit));
    assert!(stdout(&audit).contains(FEED_ID));

    let upgrade = run(&["upgrade", "--dry-run", "--"], &envs);
    assert!(upgrade.status.success(), "stderr: {}", stderr(&upgrade));
    assert!(stdout(&upgrade).starts_with("pantry upgrade (dry-run)"));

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
    assert!(text.contains("pantry (self)"));
    assert!(text.contains(&format!("{FEED_ID}  absent  —")));
    assert!(text.contains("Summary"));
    assert!(!stderr(&out).contains(&format!("{FEED_ID}  absent  —")));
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
    assert!(err.contains("pantry (self)"));
    assert!(err.contains(&format!("{FEED_ID}  absent  —")));
    assert!(err.contains("result: ok"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn status_and_self_check_warn_when_soar_bin_is_not_on_path() {
    let dir = temp_dir("path-warn");
    let home = dir.join("home");
    fs::create_dir_all(home.join(".local/share/soar/bin")).unwrap();
    let path = "/usr/bin:/bin";

    let status = run(
        &["status"],
        &[("HOME", home.to_str().unwrap()), ("PATH", path)],
    );
    assert!(
        stdout(&status).contains("not on PATH — add it to ~/.profile"),
        "stdout: {}",
        stdout(&status)
    );
    assert!(
        stderr(&status).contains(
            "pantry: PATH — ~/.local/share/soar/bin is not on PATH; re-run the pantry installer or add it to ~/.profile"
        ),
        "stderr: {}",
        stderr(&status)
    );

    let on_path = format!("{}/.local/share/soar/bin:{path}", home.display());
    let clean = run(
        &["status"],
        &[("HOME", home.to_str().unwrap()), ("PATH", &on_path)],
    );
    assert!(stdout(&clean).contains("on PATH"), "{}", stdout(&clean));
    assert!(
        !stderr(&clean).contains("pantry: PATH"),
        "{}",
        stderr(&clean)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn audit_reports_unmanaged_appimage_and_honours_config_ignore() {
    let dir = temp_dir("audit-scan");
    let home = dir.join("home");
    fs::create_dir_all(home.join("Desktop")).unwrap();
    fs::create_dir_all(home.join(".config/pantry")).unwrap();
    let app = home.join("Desktop/FooApp-1.0-x86_64.AppImage");
    let mut bytes = b"\x7fELF\x02\x01\x01\x00".to_vec();
    bytes.extend_from_slice(b"AI\x02");
    bytes.extend_from_slice(&[0u8; 32]);
    fs::write(&app, bytes).unwrap();

    let envs = [
        ("HOME", home.to_str().unwrap()),
        ("PATH", "/usr/bin:/bin"),
        (
            "XDG_CONFIG_HOME",
            home.join(".config").to_str().unwrap().to_string().leak() as &str,
        ),
    ];
    let out = run(&["audit"], &envs);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("AppImages (1)"), "{text}");
    assert!(text.contains("FooApp-1.0-x86_64.AppImage"), "{text}");
    assert!(text.contains("availability not checked"), "{text}");
    assert!(text.contains("Not supported"), "{text}");
    assert!(text.contains("flatpak:"), "{text}");
    assert!(text.contains("snap:"), "{text}");

    fs::write(
        home.join(".config/pantry/config.toml"),
        "[audit]\nignore = [\"FooApp-1.0-x86_64.AppImage\"]\n",
    )
    .unwrap();
    let out = run(&["audit"], &envs);
    let text = stdout(&out);
    assert!(!text.contains("FooApp-1.0-x86_64.AppImage"), "{text}");
    assert!(text.contains("Ignored by config: 1"), "{text}");

    let verbose = run(&["audit", "--verbose"], &envs);
    assert!(verbose.status.success(), "{}", stderr(&verbose));
    assert!(stdout(&verbose).contains("Ignored by config: 1"));

    let help = run(&["audit", "--help"], &[]);
    assert!(help.status.success());
    assert!(stdout(&help).starts_with("pantry audit"));

    let bad = run(&["audit", "--nope"], &[]);
    assert_eq!(bad.status.code(), Some(2));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn config_test_fresh_and_open_work_with_a_temp_home() {
    let dir = temp_dir("config-cmd");
    let home = dir.join("home");
    fs::create_dir_all(home.join(".config")).unwrap();
    let config_path = home.join(".config/pantry/config.toml");
    let home_str = home.to_str().unwrap().to_string();
    let xdg = home.join(".config").to_str().unwrap().to_string();
    let envs = [
        ("HOME", home_str.as_str()),
        ("XDG_CONFIG_HOME", xdg.as_str()),
    ];

    let out = run(&["config", "test"], &envs);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("config ok: no file at"),
        "{}",
        stdout(&out)
    );

    let out = run(&["config", "fresh"], &envs);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("config: wrote"), "{}", stdout(&out));
    let out = run(&["config", "test"], &envs);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("config ok:"), "{}", stdout(&out));
    let out = run(&["config", "fresh"], &envs);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("already exists"), "{}", stderr(&out));

    fs::write(&config_path, "not toml\n").unwrap();
    let out = run(&["config", "test"], &envs);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("hint: run 'pantry config fresh'"),
        "{}",
        stderr(&out)
    );
    let out = run(&["config", "fresh", "--force"], &envs);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(home.join(".config/pantry/config.toml.bak").exists());

    fs::remove_file(&config_path).unwrap();
    let out = run(
        &["config", "open"],
        &[envs[0], envs[1], ("EDITOR", "/bin/true")],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(config_path.exists());
    assert!(stdout(&out).contains("config: created"), "{}", stdout(&out));

    let help = run(&["config", "--help"], &[]);
    assert!(help.status.success());
    assert!(stdout(&help).starts_with("pantry config"));
    let missing = run(&["config"], &[]);
    assert_eq!(missing.status.code(), Some(2));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn profile_list_show_test_apply_and_status_with_a_temp_home() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("profile-cmd");
    let home = dir.join("home");
    fs::create_dir_all(home.join(".config/pantry/profiles")).unwrap();
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let log = dir.join("soar.log");
    let soar = bin.join("soar");
    fs::write(
        &soar,
        format!(
            "#!/bin/sh\ncase \"$1\" in\n  repo) echo '{{\"items\":[{{\"name\":\"soarpkgs\"}},{{\"name\":\"pantry\"}},{{\"name\":\"acme-work\"}}]}}' ;;\n  query) echo '{{\"items\":[{{\"name\":\"filezilla\",\"repo\":\"pantry\",\"version\":\"20261220-013431\"}},{{\"name\":\"filezilla\",\"repo\":\"acme-work\",\"version\":\"20261220-013431\"}}]}}' ;;\n  info) echo '{{\"items\":[]}}' ;;\n  install) echo \"$@\" >> \"{}\"; exit 0 ;;\n  *) exit 0 ;;\nesac\n",
            log.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&soar, fs::Permissions::from_mode(0o755)).unwrap();

    // apt holds an older filezilla; the profile's Soar version shadows it.
    let dpkg = bin.join("dpkg-query");
    fs::write(
        &dpkg,
        "#!/bin/sh\ncase \"$*\" in *filezilla*) echo 3.72.1-1; exit 0;; esac\nexec /usr/bin/dpkg-query \"$@\"\n",
    )
    .unwrap();
    fs::set_permissions(&dpkg, fs::Permissions::from_mode(0o755)).unwrap();
    let apt_cache = bin.join("apt-cache");
    fs::write(
        &apt_cache,
        "#!/bin/sh\nprintf 'filezilla:\\n  Installed: 3.72.1-1\\n  Candidate: 3.72.1-1\\n'\n",
    )
    .unwrap();
    fs::set_permissions(&apt_cache, fs::Permissions::from_mode(0o755)).unwrap();

    fs::write(
        home.join(".config/pantry/profiles/acme.toml"),
        "version = \"3\"\n[channels]\nsoar = [\"acme-work\"]\n[pin]\nfilezilla = \"20261220-013431\"\n",
    )
    .unwrap();
    fs::write(
        home.join(".config/pantry/config.toml"),
        "[profile]\nactive = [\"acme\"]\n",
    )
    .unwrap();

    let home_str = home.to_str().unwrap().to_string();
    let xdg = home.join(".config").to_str().unwrap().to_string();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let log_str = log.to_str().unwrap().to_string();
    let envs = [
        ("HOME", home_str.as_str()),
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("PATH", path.as_str()),
        ("SOAR_LOG", log_str.as_str()),
    ];

    let list = run(&["profile", "list"], &envs);
    assert!(list.status.success(), "{}", stderr(&list));
    assert!(stdout(&list).contains("acme"), "{}", stdout(&list));
    assert!(stdout(&list).contains("active #1"), "{}", stdout(&list));

    let show = run(&["profile", "show", "acme"], &envs);
    assert!(show.status.success(), "{}", stderr(&show));
    assert!(
        stdout(&show).contains("filezilla = 20261220-013431"),
        "{}",
        stdout(&show)
    );
    assert!(
        stdout(&show).contains("soar acme-work — configured"),
        "{}",
        stdout(&show)
    );

    let test = run(&["profile", "test", "acme"], &envs);
    assert!(test.status.success(), "{}", stderr(&test));
    assert!(
        stdout(&test).starts_with("profile ok: acme"),
        "{}",
        stdout(&test)
    );

    let dry = run(&["profile", "apply", "acme", "--dry-run"], &envs);
    assert!(dry.status.success(), "{}", stderr(&dry));
    let text = stdout(&dry);
    assert!(
        text.contains("soar install filezilla@20261220-013431:acme-work"),
        "{text}"
    );
    assert!(
        text.contains("shadowed: apt 3.72.1-1 (remove manually: sudo apt-get remove filezilla)"),
        "{text}"
    );
    assert!(!log.exists(), "dry-run must not call soar install");

    let live = run(&["profile", "apply", "acme"], &envs);
    assert!(live.status.success(), "stderr: {}", stderr(&live));
    let calls = fs::read_to_string(&log).unwrap();
    assert!(
        calls.contains("install -y filezilla@20261220-013431:acme-work"),
        "{calls}"
    );

    let status = run(&["status"], &envs);
    let status_text = stdout(&status);
    assert!(status_text.contains("Profile (acme)"), "{status_text}");
    assert!(
        status_text.contains("shadowed: apt 3.72.1-1"),
        "{status_text}"
    );

    // A per-package channel lock (host config) forces the repo, and the profile overlap
    // is reported.
    fs::write(
        home.join(".config/pantry/profiles/acme.toml"),
        "version = \"3\"\n[channel]\nfilezilla = \"acme-work\"\n[pin]\nfilezilla = \"20261220-013431\"\n",
    )
    .unwrap();
    fs::write(
        home.join(".config/pantry/config.toml"),
        "[profile]\nactive = [\"acme\"]\n[channel]\nfilezilla = \"pantry\"\n",
    )
    .unwrap();
    let locked = run(&["profile", "apply", "acme", "--dry-run"], &envs);
    assert!(locked.status.success(), "{}", stderr(&locked));
    let text = stdout(&locked);
    assert!(
        text.contains("soar install filezilla@20261220-013431:pantry"),
        "{text}"
    );
    assert!(
        text.contains(
            "note: host config overrides profile 'acme' channel filezilla acme-work → pantry"
        ),
        "{text}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn audit_reports_unmanaged_executables_and_desktop_entries() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("audit-scan2");
    let home = dir.join("home");
    fs::create_dir_all(home.join(".local/bin")).unwrap();
    fs::create_dir_all(home.join(".local/share/applications")).unwrap();
    fs::create_dir_all(home.join("apps/MyApp")).unwrap();
    let tool = home.join(".local/bin/mytool");
    fs::write(&tool, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    let launch = home.join("apps/MyApp/launch");
    fs::write(&launch, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&launch, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        home.join(".local/share/applications/myapp.desktop"),
        format!(
            "[Desktop Entry]\nName=My App\nExec={} --flag %U\n",
            launch.display()
        ),
    )
    .unwrap();

    let home_str = home.to_str().unwrap().to_string();
    let xdg = home.join(".config").to_str().unwrap().to_string();
    let envs = [
        ("HOME", home_str.as_str()),
        ("PATH", "/usr/bin:/bin"),
        ("XDG_CONFIG_HOME", xdg.as_str()),
    ];
    let out = run(&["audit"], &envs);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Unmanaged executables ("), "{text}");
    assert!(text.contains("~/.local/bin/mytool"), "{text}");
    assert!(text.contains("Desktop entries (1)"), "{text}");
    assert!(text.contains("myapp.desktop (My App)"), "{text}");

    let verbose = run(&["audit", "--verbose"], &envs);
    assert!(
        stdout(&verbose).contains("candidates: mytool"),
        "{}",
        stdout(&verbose)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn profile_installed_channel_profile_discovery_and_missing_active() {
    let dir = temp_dir("profile-installed");
    let home = dir.join("home");
    fs::create_dir_all(home.join(".config/pantry")).unwrap();
    let installed_dir =
        home.join(".local/share/soar/packages/corp-profile-1.0-abc/share/pantry/profiles");
    fs::create_dir_all(&installed_dir).unwrap();
    fs::write(
        installed_dir.join("corp.toml"),
        "[pin]\nfilezilla = \"1.0\"\n",
    )
    .unwrap();
    fs::write(
        home.join(".config/pantry/config.toml"),
        "[profile]\nactive = [\"ghost\"]\n",
    )
    .unwrap();

    let home_str = home.to_str().unwrap().to_string();
    let xdg = home.join(".config").to_str().unwrap().to_string();
    let envs = [
        ("HOME", home_str.as_str()),
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("PATH", "/usr/bin:/bin"),
    ];

    let list = run(&["profile", "list"], &envs);
    assert!(list.status.success(), "{}", stderr(&list));
    let text = stdout(&list);
    assert!(text.contains("corp"), "{text}");
    assert!(text.contains("installed channel profile"), "{text}");

    let show = run(&["profile", "show", "corp"], &envs);
    assert!(show.status.success(), "{}", stderr(&show));
    assert!(
        stdout(&show).contains("share/pantry/profiles/corp.toml"),
        "{}",
        stdout(&show)
    );

    // A local profile with the same id shadows the installed one.
    fs::create_dir_all(home.join(".config/pantry/profiles")).unwrap();
    fs::write(
        home.join(".config/pantry/profiles/corp.toml"),
        "version = \"2\"\n[pin]\nfilezilla = \"2.0\"\n",
    )
    .unwrap();
    let show = run(&["profile", "show", "corp"], &envs);
    let text = stdout(&show);
    assert!(text.contains(".config/pantry/profiles/corp.toml"), "{text}");
    assert!(!text.contains("installed channel profile"), "{text}");

    // The missing active profile is reported by status and audit, not fatal.
    let status = run(&["status"], &envs);
    assert!(
        stdout(&status).contains("missing profile: ghost"),
        "{}",
        stdout(&status)
    );
    let audit = run(&["audit"], &envs);
    assert!(audit.status.success(), "{}", stderr(&audit));
    assert!(
        stdout(&audit).contains("active profile 'ghost' not found"),
        "{}",
        stdout(&audit)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn profile_active_merge_later_wins_and_host_pin_overrides() {
    let dir = temp_dir("profile-merge");
    let home = dir.join("home");
    fs::create_dir_all(home.join(".config/pantry/profiles")).unwrap();
    fs::write(
        home.join(".config/pantry/profiles/base.toml"),
        "[pin]\nfilezilla = \"1.0\"\n",
    )
    .unwrap();
    fs::write(
        home.join(".config/pantry/profiles/acme.toml"),
        "[pin]\nfilezilla = \"2.0\"\n",
    )
    .unwrap();
    fs::write(
        home.join(".config/pantry/config.toml"),
        "[profile]\nactive = [\"base\", \"acme\"]\n",
    )
    .unwrap();
    let home_str = home.to_str().unwrap().to_string();
    let xdg = home.join(".config").to_str().unwrap().to_string();
    let envs = [
        ("HOME", home_str.as_str()),
        ("XDG_CONFIG_HOME", xdg.as_str()),
        ("PATH", "/usr/bin:/bin"),
    ];

    let status = run(&["status"], &envs);
    let text = stdout(&status);
    assert!(text.contains("Profile (base, acme)"), "{text}");
    assert!(
        text.contains("filezilla 2.0"),
        "later active profile must win: {text}"
    );
    assert!(!text.contains("filezilla 1.0"), "{text}");

    // Host [pin] is the most local layer and overrides every profile.
    fs::write(
        home.join(".config/pantry/config.toml"),
        "[profile]\nactive = [\"base\", \"acme\"]\n[pin]\nfilezilla = \"9.9\"\n",
    )
    .unwrap();
    let status = run(&["status"], &envs);
    let text = stdout(&status);
    assert!(text.contains("filezilla 9.9"), "{text}");
    assert!(
        text.contains("note: host config overrides profile 'acme' pin filezilla 2.0 → 9.9"),
        "{text}"
    );

    // audit checks the pinned versions too and reports the host/profile overlap
    let audit = run(&["audit"], &envs);
    assert!(audit.status.success(), "{}", stderr(&audit));
    let audit_text = stdout(&audit);
    assert!(audit_text.contains("Pinned versions (1)"), "{audit_text}");
    assert!(audit_text.contains("filezilla 9.9"), "{audit_text}");
    assert!(
        audit_text.contains("note: host config overrides profile 'acme' pin filezilla 2.0 → 9.9"),
        "{audit_text}"
    );

    // profile show names the host-config override of its own pin
    let show = run(&["profile", "show", "acme"], &envs);
    assert!(show.status.success(), "{}", stderr(&show));
    assert!(
        stdout(&show).contains("host config overrides profile 'acme' pin filezilla 2.0 → 9.9"),
        "{}",
        stdout(&show)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn audit_scans_local_sbin_and_configured_paths() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("audit-sbin-paths");
    let home = dir.join("home");
    fs::create_dir_all(home.join(".local/sbin")).unwrap();
    fs::create_dir_all(home.join("mytools")).unwrap();
    fs::create_dir_all(home.join(".config/pantry")).unwrap();
    let sbin_tool = home.join(".local/sbin/sbin-tool");
    fs::write(&sbin_tool, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&sbin_tool, fs::Permissions::from_mode(0o755)).unwrap();
    let extra = home.join("mytools/extratool");
    fs::write(&extra, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&extra, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        home.join(".config/pantry/config.toml"),
        "[audit]\npaths = [\"~/mytools\"]\n",
    )
    .unwrap();

    let home_str = home.to_str().unwrap().to_string();
    let xdg = home.join(".config").to_str().unwrap().to_string();
    let envs = [
        ("HOME", home_str.as_str()),
        ("PATH", "/usr/bin:/bin"),
        ("XDG_CONFIG_HOME", xdg.as_str()),
    ];
    let out = run(&["audit"], &envs);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("~/.local/sbin/sbin-tool"), "{text}");
    assert!(text.contains("~/mytools/extratool"), "{text}");
    let _ = fs::remove_dir_all(&dir);
}
