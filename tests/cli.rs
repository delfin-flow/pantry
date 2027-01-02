//! End-to-end CLI contract tests: drive the built `pantry` binary against an isolated
//! fixture (temp HOME/XDG, temp feed registry, stubbed PATH tools — no network, no host
//! state) and assert the promises in `docs/cli.md`: exit codes 0/1/2, stdout vs stderr,
//! self-check suppression, `--` handling, dry-run side-effect freedom, locale pinning,
//! typed degradation and the profile/channel/shadowing semantics.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_pantry");

const SYNTHETIC_KEY: &str =
    "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\nxgYEAAAAAAE=\n-----END PGP PUBLIC KEY BLOCK-----\n";
const SYNTHETIC_FP: &str = "BCC1653DA4E4393ADE89C8208E6D399CC45DFE81";
const FEED_ID: &str = "cli-selftest";

/// The shared fixture builder (TS-06): an isolated HOME, XDG config home, feed
/// registry, backup dir, a call log and a PATH containing only stub tools.
struct Fixture {
    dir: PathBuf,
    home: PathBuf,
    bin: PathBuf,
    feeds: PathBuf,
    backup: PathBuf,
    log: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pantry-cli-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let bin = dir.join("bin");
        let feeds = dir.join("feeds");
        let backup = dir.join("backup");
        let log = dir.join("calls.log");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&feeds).unwrap();
        let fixture = Self {
            dir,
            home,
            bin,
            feeds,
            backup,
            log,
        };
        fixture.write_feed(FEED_ID);
        // Default stubs: deterministic, offline, log every invocation.
        fixture.write_tool(
            "soar",
            "case \"$1\" in\n\
             info) if [ \"$2\" = \"--count\" ]; then echo 0; else echo '{\"items\":[]}'; fi ;;\n\
             update) : ;;\n\
             query) echo '{\"items\":[]}' ;;\n\
             repo) echo '{\"items\":[]}' ;;\n\
             *) : ;;\nesac\nexit 0\n",
        );
        fixture.write_tool(
            "apt",
            "case \"$1\" in list) echo 'Listing...' ;; esac\nexit 0\n",
        );
        fixture.write_tool("apt-get", "exit 0\n");
        fixture.write_tool(
            "dpkg-query",
            "case \"$1\" in\n\
             -S) echo 'dpkg-query: no path found matching pattern' >&2; exit 1 ;;\n\
             -W) echo \"dpkg-query: no packages found matching $3\" >&2; exit 1 ;;\n\
             esac\nexit 0\n",
        );
        fixture.write_tool(
            "apt-cache",
            "printf '%s:\\n  Installed: (none)\\n  Candidate: (none)\\n' \"$2\"\nexit 0\n",
        );
        fixture.write_tool("curl", "echo 'stub curl: network disabled' >&2\nexit 7\n");
        fixture
    }

    /// Write (or replace) a stub tool in the fixture's PATH; every call is logged.
    fn write_tool(&self, name: &str, body: &str) {
        let path = self.bin.join(name);
        let script = format!("#!/bin/sh\necho \"{name} $*\" >> \"$PANTRY_TEST_LOG\"\n{body}");
        fs::write(&path, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn write_feed(&self, id: &str) {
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
        fs::write(self.feeds.join(format!("{id}.toml")), text).unwrap();
    }

    fn write_home_file(&self, rel: &str, text: &str) -> PathBuf {
        let path = self.home.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, text).unwrap();
        path
    }

    fn base_envs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("HOME", self.home.display().to_string()),
            (
                "XDG_CONFIG_HOME",
                self.home.join(".config").display().to_string(),
            ),
            ("PATH", self.bin.display().to_string()),
            ("PANTRY_FEEDS_DIR", self.feeds.display().to_string()),
            ("PANTRY_BACKUP_DIR", self.backup.display().to_string()),
            ("PANTRY_TEST_LOG", self.log.display().to_string()),
        ]
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_env(args, &[])
    }

    fn run_env(&self, args: &[&str], extra: &[(&str, &str)]) -> Output {
        let mut command = Command::new(BIN);
        command.args(args);
        for key in [
            "HOME",
            "XDG_CONFIG_HOME",
            "PATH",
            "PANTRY_FEEDS_DIR",
            "PANTRY_BACKUP_DIR",
            "PANTRY_TEST_LOG",
            "EDITOR",
            "VISUAL",
        ] {
            command.env_remove(key);
        }
        for (key, value) in self.base_envs() {
            command.env(key, value);
        }
        for (key, value) in extra {
            command.env(key, value);
        }
        command.output().unwrap()
    }

    fn log(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn assert_usage_error(out: &Output, args: &[&str], needle: &str) {
    assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(out));
    assert_eq!(stdout(out), "", "{args:?}");
    let err = stderr(out);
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

#[test]
fn version_and_help_are_clean() {
    let fx = Fixture::new("help");
    let out = fx.run(&["--version"]);
    assert!(out.status.success());
    assert_eq!(
        stdout(&out),
        format!("pantry {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(stderr(&out), "");

    for args in [
        vec!["--help"],
        vec!["help"],
        vec!["status", "--help"],
        vec!["feeds", "--help"],
        vec!["feeds", "help"],
        vec!["feeds", "audit", "--help"],
        vec!["feeds", "apply", "-h"],
        vec!["feeds", "remove", "--help"],
        vec!["feeds", "apply", FEED_ID, "--help"],
        vec!["feeds", "audit", "--help", "extra"],
        vec!["upgrade", "--help"],
        vec!["upgrade", "-h"],
        vec!["upgrade", "--yes", "--help"],
        vec!["status", "--help", "extra"],
        vec!["audit", "--help"],
        vec!["config", "--help"],
        vec!["config", "help"],
        vec!["profile", "--help"],
        vec!["profile", "help"],
    ] {
        let out = fx.run(&args);
        assert!(out.status.success(), "{args:?}");
        assert!(!stdout(&out).is_empty(), "{args:?}");
        assert_eq!(stderr(&out), "", "{args:?}");
    }
    // help never touches the host tools
    assert_eq!(fx.log(), "");
}

#[test]
fn usage_errors_exit_2_on_stderr_without_self_check() {
    let fx = Fixture::new("usage");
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
        // AR-35: profile/config/audit option grammar is strict everywhere
        (
            &["profile", "show", "foo", "extra"],
            "unexpected argument 'extra'",
        ),
        (
            &["profile", "show", "--bogus", "foo"],
            "unknown option '--bogus'",
        ),
        (
            &["profile", "test", "--bogus", "foo"],
            "unknown option '--bogus'",
        ),
        (
            &["profile", "apply", "foo", "extra"],
            "unexpected argument 'extra'",
        ),
        (&["profile", "list", "extra"], "unexpected argument 'extra'"),
        (&["profile", "bogus"], "unknown profile action"),
        (&["profile"], "missing profile action"),
        (&["audit", "--dry-run"], "unknown option '--dry-run'"),
        (&["audit", "--nope"], "unknown option '--nope'"),
        (&["config", "test", "--nope"], "unknown option '--nope'"),
        (&["config", "fresh", "--bogus"], "unknown option '--bogus'"),
        (&["config", "open", "--nope"], "unknown option '--nope'"),
        (&["config"], "missing config action"),
        (&["config", "bogus"], "unknown config action"),
    ];
    for (args, needle) in cases {
        let out = fx.run(args);
        assert_usage_error(&out, args, needle);
    }
    assert_eq!(fx.log(), "", "usage errors must not delegate");
}

#[test]
fn help_alias_is_positional_to_the_action_slot_only() {
    let fx = Fixture::new("help-pos");
    // `help` is a plain positional after the action — never a help flag
    let out = fx.run(&["profile", "show", "help"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("profile 'help' not found"),
        "{}",
        stderr(&out)
    );
    let out = fx.run(&["feeds", "apply", "help", "--dry-run"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("unknown feed 'help'"),
        "{}",
        stderr(&out)
    );
    // and `--` before the action is accepted
    let out = fx.run(&["profile", "--", "list"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let out = fx.run(&["feeds", "--", "audit"]);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn feed_id_errors_distinguish_format_from_lookup() {
    let fx = Fixture::new("feed-id-errors");
    for args in [
        vec!["feeds", "apply", "bad/id", "--dry-run"],
        vec!["feeds", "remove", "bad/id", "--dry-run"],
    ] {
        let out = fx.run(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
        assert!(stderr(&out).contains("invalid feed id"), "{args:?}");
    }

    for args in [
        vec!["feeds", "apply", "no-such-feed", "--dry-run"],
        vec!["feeds", "remove", "no-such-feed", "--dry-run"],
    ] {
        let out = fx.run(&args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", stderr(&out));
        assert!(
            stderr(&out).contains("unknown feed 'no-such-feed'"),
            "{args:?}"
        );
    }
}

#[test]
fn broken_feed_registry_makes_audit_exit_1() {
    let fx = Fixture::new("audit-broken");
    let broken = fx.dir.join("broken-feeds");
    fs::create_dir_all(&broken).unwrap();
    fs::write(broken.join("broken.toml"), "id = \"broken\"\n").unwrap();
    let out = fx.run_env(
        &["feeds", "audit"],
        &[("PANTRY_FEEDS_DIR", broken.to_str().unwrap())],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(stdout(&out), "");
    assert!(stderr(&out).starts_with("error: "), "{}", stderr(&out));
}

#[test]
fn feeds_audit_prints_report_on_stdout_and_skips_self_check() {
    let fx = Fixture::new("audit");
    let out = fx.run(&["feeds", "audit"]);
    assert!(out.status.success());
    assert!(stdout(&out).contains(&format!("{FEED_ID}  absent  —")));
    assert_eq!(stderr(&out), "");
    assert_eq!(fx.log(), "", "an audit never delegates");
}

#[test]
fn feeds_apply_dry_run_writes_nothing_and_marks_dry_run() {
    let fx = Fixture::new("apply-dry");
    let target = "/etc/apt/sources.list.d/pantry-cli-selftest.sources";
    let existed = Path::new(target).exists();
    let out = fx.run(&["feeds", "apply", FEED_ID, "--dry-run"]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.starts_with(&format!("pantry feeds apply {FEED_ID} (dry-run)\n")));
    assert!(text.contains("Signed-By: /etc/apt/keyrings/pantry-cli-selftest.asc"));
    assert!(!fx.backup.exists(), "dry-run must not create a backup dir");
    if !existed {
        assert!(!Path::new(target).exists(), "dry-run must not write /etc");
    }
}

#[test]
fn double_dash_ends_option_parsing_and_dry_run_remove_is_side_effect_free() {
    let fx = Fixture::new("remove-dry");
    fx.write_feed("-selftest");

    let bad = fx.run(&["feeds", "remove", "--dry-run", "--bogus"]);
    assert_eq!(bad.status.code(), Some(2));

    let out = fx.run(&["feeds", "remove", "--dry-run", "--", "-selftest"]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert!(stdout(&out).starts_with("pantry feeds remove -selftest (dry-run)\n"));
    assert!(!fx.backup.exists(), "dry-run must not create a backup dir");
}

#[test]
fn double_dash_is_accepted_across_commands_and_actions() {
    let fx = Fixture::new("double-dash");

    let status = fx.run(&["status", "--"]);
    assert_ne!(status.status.code(), Some(2), "stderr: {}", stderr(&status));

    let audit = fx.run(&["feeds", "audit", "--"]);
    assert!(audit.status.success(), "stderr: {}", stderr(&audit));
    assert!(stdout(&audit).contains(FEED_ID));

    let upgrade = fx.run(&["upgrade", "--dry-run", "--"]);
    assert!(upgrade.status.success(), "stderr: {}", stderr(&upgrade));
    assert!(stdout(&upgrade).starts_with("pantry upgrade (dry-run)"));
}

#[test]
fn upgrade_dry_run_is_offline_and_keeps_the_feeds_audit_on_stdout() {
    let fx = Fixture::new("upgrade-dry");
    let out = fx.run(&["upgrade", "--dry-run"]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.starts_with("pantry upgrade (dry-run)"));
    assert!(text.contains("pantry (self)"));
    assert!(text.contains(&format!("{FEED_ID}  absent  —")));
    assert!(text.contains("Summary"));
    assert!(!stderr(&out).contains(&format!("{FEED_ID}  absent  —")));
    // AR-39: the dry-run must not make a network request — and never runs the delegates
    let log = fx.log();
    assert!(!log.contains("curl"), "dry-run must not call curl: {log}");
    assert!(!log.contains("apt-get"), "dry-run must not run apt: {log}");
    assert!(
        !log.contains("soar update"),
        "dry-run must not run soar: {log}"
    );
}

#[test]
fn upgrade_live_keeps_the_feeds_audit_off_stdout() {
    let fx = Fixture::new("upgrade-live");
    let out = fx.run(&["upgrade"]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert_eq!(stdout(&out), "", "live upgrade must not write to stdout");
    let err = stderr(&out);
    assert!(err.contains("pantry (self)"));
    assert!(err.contains(&format!("{FEED_ID}  absent  —")));
    assert!(err.contains("result: ok"));
    let log = fx.log();
    assert!(log.contains("soar update"), "{log}");
    assert!(log.contains("apt-get upgrade"), "{log}");
}

#[test]
fn status_and_self_check_warn_when_soar_bin_is_not_on_path() {
    let fx = Fixture::new("path-warn");
    fs::create_dir_all(fx.home.join(".local/share/soar/bin")).unwrap();
    let path = fx.bin.display().to_string();

    let status = fx.run(&["status"]);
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

    let on_path = format!("{}/.local/share/soar/bin:{path}", fx.home.display());
    let clean = fx.run_env(&["status"], &[("PATH", &on_path)]);
    assert!(stdout(&clean).contains("on PATH"), "{}", stdout(&clean));
    assert!(
        !stderr(&clean).contains("pantry: PATH"),
        "{}",
        stderr(&clean)
    );
}

#[test]
fn audit_reports_unmanaged_appimage_and_honours_config_ignore() {
    let fx = Fixture::new("audit-scan");
    fs::create_dir_all(fx.home.join("Desktop")).unwrap();
    let app = fx.home.join("Desktop/FooApp-1.0-x86_64.AppImage");
    let mut bytes = b"\x7fELF\x02\x01\x01\x00".to_vec();
    bytes.extend_from_slice(b"AI\x02");
    bytes.extend_from_slice(&[0u8; 32]);
    fs::write(&app, bytes).unwrap();

    let out = fx.run(&["audit"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("AppImages (1)"), "{text}");
    assert!(text.contains("FooApp-1.0-x86_64.AppImage"), "{text}");
    assert!(text.contains("Not supported"), "{text}");
    assert!(text.contains("flatpak:"), "{text}");
    assert!(text.contains("snap:"), "{text}");

    fx.write_home_file(
        ".config/pantry/config.toml",
        "[audit]\nignore = [\"FooApp-1.0-x86_64.AppImage\"]\n",
    );
    let out = fx.run(&["audit"]);
    let text = stdout(&out);
    assert!(!text.contains("FooApp-1.0-x86_64.AppImage"), "{text}");
    assert!(text.contains("Ignored by config: 1"), "{text}");

    let verbose = fx.run(&["audit", "--verbose"]);
    assert!(verbose.status.success(), "{}", stderr(&verbose));
    assert!(stdout(&verbose).contains("Ignored by config: 1"));
}

#[test]
fn config_test_fresh_and_open_work_with_a_temp_home() {
    let fx = Fixture::new("config-cmd");
    let config_path = fx.home.join(".config/pantry/config.toml");

    let out = fx.run(&["config", "test"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("config ok: no file at"),
        "{}",
        stdout(&out)
    );

    // AR-34: a write notice goes to stderr; stdout stays empty
    let out = fx.run(&["config", "fresh"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "",
        "config fresh must not write notices to stdout"
    );
    assert!(stderr(&out).contains("config: wrote"), "{}", stderr(&out));
    let out = fx.run(&["config", "test"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("config ok:"), "{}", stdout(&out));
    let out = fx.run(&["config", "fresh"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("already exists"), "{}", stderr(&out));

    fs::write(&config_path, "not toml\n").unwrap();
    let out = fx.run(&["config", "test"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("hint: run 'pantry config fresh'"),
        "{}",
        stderr(&out)
    );
    let out = fx.run(&["config", "fresh", "--force"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let backup = fx.home.join(".config/pantry/config.toml.bak");
    assert!(backup.exists());
    assert!(fs::read_to_string(&backup).unwrap().contains("not toml"));

    // a second --force must not clobber the first backup (AR-36)
    fs::write(&config_path, "[audit]\nignore = [\"x\"]\n").unwrap();
    let out = fx.run(&["config", "fresh", "--force"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(fx.home.join(".config/pantry/config.toml.bak.1").exists());
    assert!(fs::read_to_string(&backup).unwrap().contains("not toml"));

    fs::remove_file(&config_path).unwrap();
    let out = fx.run_env(&["config", "open"], &[("EDITOR", "/bin/true")]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(config_path.exists());
    assert_eq!(
        stdout(&out),
        "",
        "config open must not write notices to stdout"
    );
    assert!(stderr(&out).contains("config: created"), "{}", stderr(&out));

    // no editor available: the path is the result (stdout)
    fs::remove_file(&config_path).unwrap();
    let out = fx.run(&["config", "open"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("config: /"), "{}", stdout(&out));
}

fn write_profile_fixture_stubs(fx: &Fixture) {
    fx.write_tool(
        "soar",
        "case \"$1\" in\n\
         repo) echo '{\"items\":[{\"name\":\"soarpkgs\"},{\"name\":\"pantry\"},{\"name\":\"acme-work\"}]}' ;;\n\
         query) echo '{\"items\":[{\"name\":\"filezilla\",\"repo\":\"pantry\",\"version\":\"20261220-013431\"},{\"name\":\"filezilla\",\"repo\":\"acme-work\",\"version\":\"20261220-013431\"}]}' ;;\n\
         info) echo '{\"items\":[]}' ;;\n\
         install) exit 0 ;;\n\
         *) exit 0 ;;\nesac\n",
    );
    fx.write_tool(
        "dpkg-query",
        "case \"$*\" in *filezilla*) echo 3.72.1-1; exit 0;; esac\n\
         echo 'dpkg-query: no packages found matching' >&2\nexit 1\n",
    );
    fx.write_tool(
        "apt-cache",
        "printf 'filezilla:\\n  Installed: 3.72.1-1\\n  Candidate: 3.72.1-1\\n'\n",
    );
}

#[test]
fn profile_list_show_test_apply_and_status_with_a_temp_home() {
    let fx = Fixture::new("profile-cmd");
    write_profile_fixture_stubs(&fx);
    fx.write_home_file(
        ".config/pantry/profiles/acme.toml",
        "version = \"3\"\n[channels]\nsoar = [\"acme-work\"]\n[pin]\nfilezilla = \"20261220-013431\"\n",
    );
    fx.write_home_file(
        ".config/pantry/config.toml",
        "[profile]\nactive = [\"acme\"]\n",
    );

    let list = fx.run(&["profile", "list"]);
    assert!(list.status.success(), "{}", stderr(&list));
    assert!(stdout(&list).contains("acme"), "{}", stdout(&list));
    assert!(stdout(&list).contains("active #1"), "{}", stdout(&list));
    assert!(stdout(&list).contains("version 3"), "{}", stdout(&list));

    let show = fx.run(&["profile", "show", "acme"]);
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

    let test = fx.run(&["profile", "test", "acme"]);
    assert!(test.status.success(), "{}", stderr(&test));
    assert!(
        stdout(&test).starts_with("profile ok: acme"),
        "{}",
        stdout(&test)
    );

    let dry = fx.run(&["profile", "apply", "acme", "--dry-run"]);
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
    assert!(
        !fx.log().contains("install -y"),
        "dry-run must not call soar install"
    );

    let live = fx.run(&["profile", "apply", "acme"]);
    assert!(live.status.success(), "stderr: {}", stderr(&live));
    let log = fx.log();
    assert!(
        log.contains("soar install -y filezilla@20261220-013431:acme-work"),
        "{log}"
    );

    let status = fx.run(&["status"]);
    let status_text = stdout(&status);
    assert!(status_text.contains("Profile (acme)"), "{status_text}");
    assert!(
        status_text.contains("shadowed: apt 3.72.1-1"),
        "{status_text}"
    );

    // A per-package channel lock (host config) forces the repo, and the profile overlap
    // is reported.
    fx.write_home_file(
        ".config/pantry/profiles/acme.toml",
        "version = \"3\"\n[channel]\nfilezilla = \"acme-work\"\n[pin]\nfilezilla = \"20261220-013431\"\n",
    );
    fx.write_home_file(
        ".config/pantry/config.toml",
        "[profile]\nactive = [\"acme\"]\n[channel]\nfilezilla = \"pantry\"\n",
    );
    let locked = fx.run(&["profile", "apply", "acme", "--dry-run"]);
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
}

#[test]
fn audit_reports_unmanaged_executables_and_desktop_entries() {
    use std::os::unix::fs::PermissionsExt;

    let fx = Fixture::new("audit-scan2");
    fs::create_dir_all(fx.home.join(".local/bin")).unwrap();
    fs::create_dir_all(fx.home.join(".local/share/applications")).unwrap();
    fs::create_dir_all(fx.home.join("apps/MyApp")).unwrap();
    let tool = fx.home.join(".local/bin/mytool");
    fs::write(&tool, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    let launch = fx.home.join("apps/MyApp/launch");
    fs::write(&launch, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&launch, fs::Permissions::from_mode(0o755)).unwrap();
    fx.write_home_file(
        ".local/share/applications/myapp.desktop",
        &format!(
            "[Desktop Entry]\nName=My App\nExec={} --flag %U\n",
            launch.display()
        ),
    );

    let out = fx.run(&["audit"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Unmanaged executables ("), "{text}");
    assert!(text.contains("~/.local/bin/mytool"), "{text}");
    assert!(text.contains("Desktop entries (1)"), "{text}");
    assert!(text.contains("myapp.desktop (My App)"), "{text}");

    let verbose = fx.run(&["audit", "--verbose"]);
    assert!(
        stdout(&verbose).contains("candidates: mytool"),
        "{}",
        stdout(&verbose)
    );
}

#[test]
fn profile_installed_channel_profile_discovery_and_missing_active() {
    let fx = Fixture::new("profile-installed");
    let installed_dir = fx
        .home
        .join(".local/share/soar/packages/corp-profile-1.0-abc/share/pantry/profiles");
    fs::create_dir_all(&installed_dir).unwrap();
    fs::write(
        installed_dir.join("corp.toml"),
        "[pin]\nfilezilla = \"1.0\"\n",
    )
    .unwrap();
    fx.write_home_file(
        ".config/pantry/config.toml",
        "[profile]\nactive = [\"ghost\"]\n",
    );

    let list = fx.run(&["profile", "list"]);
    assert!(list.status.success(), "{}", stderr(&list));
    let text = stdout(&list);
    assert!(text.contains("corp"), "{text}");
    assert!(text.contains("installed channel profile"), "{text}");

    let show = fx.run(&["profile", "show", "corp"]);
    assert!(show.status.success(), "{}", stderr(&show));
    assert!(
        stdout(&show).contains("share/pantry/profiles/corp.toml"),
        "{}",
        stdout(&show)
    );

    // A local profile with the same id shadows the installed one.
    fx.write_home_file(
        ".config/pantry/profiles/corp.toml",
        "version = \"2\"\n[pin]\nfilezilla = \"2.0\"\n",
    );
    let show = fx.run(&["profile", "show", "corp"]);
    let text = stdout(&show);
    assert!(text.contains(".config/pantry/profiles/corp.toml"), "{text}");
    assert!(!text.contains("installed channel profile"), "{text}");
    // TS-03/decision 0022: the revision difference is surfaced, not silent
    assert!(
        text.contains("note: local profile 'corp' version 2 shadows installed version"),
        "{text}"
    );

    // The missing active profile is reported by status and audit, not fatal.
    let status = fx.run(&["status"]);
    assert!(
        stdout(&status).contains("missing profile: ghost"),
        "{}",
        stdout(&status)
    );
    let audit = fx.run(&["audit"]);
    assert!(audit.status.success(), "{}", stderr(&audit));
    assert!(
        stdout(&audit).contains("active profile 'ghost' not found"),
        "{}",
        stdout(&audit)
    );
}

#[test]
fn profile_duplicate_installed_ids_are_reported_not_silent() {
    let fx = Fixture::new("profile-dup-installed");
    let pkg_a = fx
        .home
        .join(".local/share/soar/packages/pkg-a/share/pantry/profiles");
    let pkg_b = fx
        .home
        .join(".local/share/soar/packages/pkg-b/share/pantry/profiles");
    fs::create_dir_all(&pkg_a).unwrap();
    fs::create_dir_all(&pkg_b).unwrap();
    fs::write(pkg_a.join("corp.toml"), "[pin]\nfoo = \"1.0\"\n").unwrap();
    fs::write(pkg_b.join("corp.toml"), "[pin]\nfoo = \"2.0\"\n").unwrap();
    fx.write_home_file(
        ".config/pantry/config.toml",
        "[profile]\nactive = [\"corp\"]\n",
    );

    let list = fx.run(&["profile", "list"]);
    assert!(list.status.success(), "{}", stderr(&list));
    let text = stdout(&list);
    assert!(
        text.contains("foo = \"1.0\"") || text.contains("1 pin(s)"),
        "{text}"
    );
    assert!(
        text.contains("conflict: profile 'corp' provided by both"),
        "duplicate installed ids must be reported: {text}"
    );
    assert!(text.contains("pkg-a"), "{text}");
    assert!(text.contains("pkg-b"), "{text}");
}

#[test]
fn profile_active_merge_later_wins_and_host_pin_overrides() {
    let fx = Fixture::new("profile-merge");
    fx.write_home_file(
        ".config/pantry/profiles/base.toml",
        "[pin]\nfilezilla = \"1.0\"\n",
    );
    fx.write_home_file(
        ".config/pantry/profiles/acme.toml",
        "[pin]\nfilezilla = \"2.0\"\n",
    );
    fx.write_home_file(
        ".config/pantry/config.toml",
        "[profile]\nactive = [\"base\", \"acme\"]\n",
    );

    let status = fx.run(&["status"]);
    let text = stdout(&status);
    assert!(text.contains("Profile (base, acme)"), "{text}");
    assert!(
        text.contains("filezilla 2.0"),
        "later active profile must win: {text}"
    );
    assert!(!text.contains("filezilla 1.0"), "{text}");

    // Host [pin] is the most local layer and overrides every profile.
    fx.write_home_file(
        ".config/pantry/config.toml",
        "[profile]\nactive = [\"base\", \"acme\"]\n[pin]\nfilezilla = \"9.9\"\n",
    );
    let status = fx.run(&["status"]);
    let text = stdout(&status);
    assert!(text.contains("filezilla 9.9"), "{text}");
    assert!(
        text.contains("note: host config overrides profile 'acme' pin filezilla 2.0 → 9.9"),
        "{text}"
    );

    // audit checks the pinned versions too and reports the host/profile overlap
    let audit = fx.run(&["audit"]);
    assert!(audit.status.success(), "{}", stderr(&audit));
    let audit_text = stdout(&audit);
    assert!(audit_text.contains("Pinned versions (1)"), "{audit_text}");
    assert!(audit_text.contains("filezilla 9.9"), "{audit_text}");
    assert!(
        audit_text.contains("note: host config overrides profile 'acme' pin filezilla 2.0 → 9.9"),
        "{audit_text}"
    );

    // profile show names the host-config override of its own pin
    let show = fx.run(&["profile", "show", "acme"]);
    assert!(show.status.success(), "{}", stderr(&show));
    assert!(
        stdout(&show).contains("host config overrides profile 'acme' pin filezilla 2.0 → 9.9"),
        "{}",
        stdout(&show)
    );
}

#[test]
fn audit_scans_local_sbin_and_configured_paths() {
    use std::os::unix::fs::PermissionsExt;

    let fx = Fixture::new("audit-sbin-paths");
    fs::create_dir_all(fx.home.join(".local/sbin")).unwrap();
    fs::create_dir_all(fx.home.join("mytools")).unwrap();
    let sbin_tool = fx.home.join(".local/sbin/sbin-tool");
    fs::write(&sbin_tool, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&sbin_tool, fs::Permissions::from_mode(0o755)).unwrap();
    let extra = fx.home.join("mytools/extratool");
    fs::write(&extra, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&extra, fs::Permissions::from_mode(0o755)).unwrap();
    fx.write_home_file(
        ".config/pantry/config.toml",
        "[audit]\npaths = [\"~/mytools\"]\n",
    );

    let out = fx.run(&["audit"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("~/.local/sbin/sbin-tool"), "{text}");
    assert!(text.contains("~/mytools/extratool"), "{text}");
}

#[test]
fn profile_discovery_follows_the_root_soar_reports() {
    // TS-03: discovery is not a blind hardcoded-path guess — `soar info -j` reports
    // each installed package's `installed_path`; its parent dir is the packages root.
    let fx = Fixture::new("profile-reported-root");
    let pkg_dir = fx.dir.join("custom-soar-root/packages/corp-1.0-abc");
    let profiles = pkg_dir.join("share/pantry/profiles");
    fs::create_dir_all(&profiles).unwrap();
    fs::write(profiles.join("corp.toml"), "[pin]\nfoo = \"1.0\"\n").unwrap();
    fx.write_tool(
        "soar",
        &format!(
            "case \"$1\" in\n\
             info)\n\
               if [ \"$2\" = \"--count\" ]; then echo 0; else\n\
                 echo '{{\"items\":[{{\"name\":\"corp-pkg\",\"repo\":\"acme\",\"version\":\"1.0\",\"installed_path\":\"{}\"}}]}}'\n\
               fi ;;\n\
             query) echo '{{\"items\":[]}}' ;;\n\
             repo) echo '{{\"items\":[]}}' ;;\n\
             *) exit 0 ;;\nesac\n",
            pkg_dir.display()
        ),
    );

    let list = fx.run(&["profile", "list"]);
    assert!(list.status.success(), "{}", stderr(&list));
    let text = stdout(&list);
    assert!(text.contains("corp"), "{text}");
    assert!(text.contains("installed channel profile"), "{text}");
    assert!(text.contains("custom-soar-root"), "{text}");

    let show = fx.run(&["profile", "show", "corp"]);
    assert!(show.status.success(), "{}", stderr(&show));
    assert!(
        stdout(&show).contains("custom-soar-root"),
        "{}",
        stdout(&show)
    );
    assert!(stdout(&show).contains("foo = 1.0"), "{}", stdout(&show));
}

// ---------------------------------------------------------------------------
// AR-29 / AR-30 / AR-33 / TS-02..TS-04: locale, locks, shadows, precedence, degradation
// ---------------------------------------------------------------------------

#[test]
fn locale_is_pinned_for_every_delegated_capture() {
    let fx = Fixture::new("locale");
    // every delegated tool records the LC_ALL it was called with
    fx.write_tool(
        "soar",
        "echo \"soar-lc=$LC_ALL\" >> \"$PANTRY_TEST_LOG\"\nexit 0\n",
    );
    fs::create_dir_all(fx.home.join("Desktop")).unwrap();
    let app = fx.home.join("Desktop/Foo-1.0.AppImage");
    fs::write(
        &app,
        [b"\x7fELF\x02\x01\x01\x00".as_slice(), b"AI\x02", &[0u8; 16]].concat(),
    )
    .unwrap();
    fx.write_home_file(
        ".config/pantry/profiles/p.toml",
        "[channels]\nsoar = [\"pantry\"]\n",
    );
    fx.write_home_file(
        ".config/pantry/config.toml",
        "[profile]\nactive = [\"p\"]\n",
    );

    let _ = fx.run(&["status"]);
    let _ = fx.run(&["profile", "test", "p"]);
    let _ = fx.run(&["audit"]);

    let log = fx.log();
    let soar_calls: Vec<&str> = log
        .lines()
        .filter(|line| line.starts_with("soar-lc="))
        .collect();
    assert!(!soar_calls.is_empty(), "expected delegated calls: {log}");
    for line in soar_calls {
        assert_eq!(line, "soar-lc=C", "{}", log);
    }
    // the generic log lines also captured LC_ALL via the standard stub prefix? (no:
    // write_tool replaced the stub) — the soar-lc lines above are the evidence.
}

#[test]
fn channel_lock_is_not_bypassed_by_an_installed_copy_from_another_repo() {
    let fx = Fixture::new("channel-lock-installed");
    fx.write_tool(
        "soar",
        "case \"$1\" in\n\
         repo) echo '{\"items\":[{\"name\":\"soarpkgs\"},{\"name\":\"pantry\"},{\"name\":\"acme-work\"}]}' ;;\n\
         info) echo '{\"items\":[{\"name\":\"filezilla\",\"repo\":\"soarpkgs\",\"version\":\"20261220-013431\"}]}' ;;\n\
         query) echo '{\"items\":[{\"name\":\"filezilla\",\"repo\":\"soarpkgs\",\"version\":\"20261220-013431\"},{\"name\":\"filezilla\",\"repo\":\"acme-work\",\"version\":\"20261220-013431\"}]}' ;;\n\
         *) exit 0 ;;\nesac\n",
    );
    fx.write_home_file(
        ".config/pantry/profiles/acme.toml",
        "[channel]\nfilezilla = \"acme-work\"\n[pin]\nfilezilla = \"20261220-013431\"\n",
    );

    let out = fx.run(&["profile", "apply", "acme", "--dry-run"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    // the installed copy from soarpkgs must NOT satisfy the acme-work lock
    assert!(
        text.contains("soar install filezilla@20261220-013431:acme-work"),
        "{text}"
    );
    assert!(
        text.contains(
            "shadowed: soar 20261220-013431 (soarpkgs) (remove manually: soar remove filezilla)"
        ),
        "{text}"
    );
    assert!(text.contains("unavailable: 0"), "{text}");

    // status reports the same lock/shadow view
    fx.write_home_file(
        ".config/pantry/config.toml",
        "[profile]\nactive = [\"acme\"]\n",
    );
    let status = fx.run(&["status"]);
    let status_text = stdout(&status);
    assert!(
        status_text.contains("soar install filezilla@20261220-013431:acme-work"),
        "{status_text}"
    );
    assert!(
        status_text.contains("shadowed: soar 20261220-013431 (soarpkgs)"),
        "{status_text}"
    );
}

#[test]
fn reports_repo_vs_repo_shadowing_and_library_pins() {
    let fx = Fixture::new("repo-shadow-library");
    fx.write_tool(
        "soar",
        "case \"$1\" in\n\
         repo) echo '{\"items\":[{\"name\":\"soarpkgs\"},{\"name\":\"pantry\"},{\"name\":\"acme-work\"}]}' ;;\n\
         info) echo '{\"items\":[{\"name\":\"libssl3\",\"repo\":\"soarpkgs\",\"version\":\"3.5.1\"},{\"name\":\"libfoo\",\"repo\":\"soarpkgs\",\"version\":\"1.0\"}]}' ;;\n\
         query)\n\
           case \"$2\" in\n\
             libssl3) echo '{\"items\":[{\"name\":\"libssl3\",\"repo\":\"pantry\",\"version\":\"3.5.0\"},{\"name\":\"libssl3\",\"repo\":\"acme-work\",\"version\":\"3.5.0\"}]}' ;;\n\
             *) echo '{\"items\":[]}' ;;\n\
           esac ;;\n\
         *) exit 0 ;;\nesac\n",
    );
    fx.write_tool(
        "dpkg-query",
        "case \"$*\" in *libfoo*) echo 2.0; exit 0;; esac\n\
         echo 'dpkg-query: no packages found matching' >&2\nexit 1\n",
    );
    fx.write_tool(
        "apt-cache",
        "case \"$2\" in libfoo) printf 'libfoo:\\n  Installed: 2.0\\n  Candidate: 2.0\\n' ;; *) printf '%s:\\n  Candidate: (none)\\n' \"$2\" ;; esac\n",
    );
    fx.write_home_file(
        ".config/pantry/profiles/acme.toml",
        "[channels]\nsoar = [\"acme-work\"]\n[pin]\nlibssl3 = \"3.5.0\"\nlibfoo = \"2.0\"\n",
    );

    let out = fx.run(&["profile", "apply", "acme", "--dry-run"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    // library pinned to a profile channel; the other repo's copy is shadowed
    assert!(
        text.contains(
            "libssl3 3.5.0 — installed 3.5.1 (soar) → soar install libssl3@3.5.0:acme-work"
        ),
        "{text}"
    );
    assert!(
        text.contains("shadowed: soar 3.5.1 (soarpkgs) (remove manually: soar remove libssl3)"),
        "{text}"
    );
    // apt already has the pin; the Soar copy is shadowed (library semantics, decision 0022)
    assert!(
        text.contains("libfoo 2.0 — ok (installed 2.0, apt)"),
        "{text}"
    );
    assert!(
        text.contains("shadowed: soar 1.0 (soarpkgs) (remove manually: soar remove libfoo)"),
        "{text}"
    );
    assert!(text.contains("shadowed: 2"), "{text}");
}

#[test]
fn profile_precedence_resolves_across_three_repos() {
    let fx = Fixture::new("precedence");
    fx.write_tool(
        "soar",
        "case \"$1\" in\n\
         repo) echo '{\"items\":[{\"name\":\"pantry\"},{\"name\":\"soarpkgs\"},{\"name\":\"acme-work\"}]}' ;;\n\
         info) echo '{\"items\":[]}' ;;\n\
         query)\n\
           case \"$2\" in\n\
             tool) echo '{\"items\":[{\"name\":\"tool\",\"repo\":\"pantry\",\"version\":\"1.0\"},{\"name\":\"tool\",\"repo\":\"soarpkgs\",\"version\":\"1.0\"},{\"name\":\"tool\",\"repo\":\"acme-work\",\"version\":\"1.0\"}]}' ;;\n\
             other) echo '{\"items\":[{\"name\":\"other\",\"repo\":\"pantry\",\"version\":\"1.0\"},{\"name\":\"other\",\"repo\":\"soarpkgs\",\"version\":\"1.0\"}]}' ;;\n\
             *) echo '{\"items\":[]}' ;;\n\
           esac ;;\n\
         *) exit 0 ;;\nesac\n",
    );
    fx.write_home_file(
        ".config/pantry/profiles/acme.toml",
        "[channels]\nsoar = [\"acme-work\"]\n[pin]\ntool = \"1.0\"\nother = \"1.0\"\n",
    );

    let out = fx.run(&["profile", "apply", "acme", "--dry-run"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    // the profile channel wins over configured repos
    assert!(text.contains("soar install tool@1.0:acme-work"), "{text}");
    // no profile channel provides `other`: the later configured repo (soarpkgs) wins
    // over the `pantry` default and over the earlier configured repo
    assert!(text.contains("soar install other@1.0:soarpkgs"), "{text}");

    // and the same precedence through `status`
    fx.write_home_file(
        ".config/pantry/config.toml",
        "[profile]\nactive = [\"acme\"]\n",
    );
    let status = fx.run(&["status"]);
    let status_text = stdout(&status);
    assert!(
        status_text.contains("soar install tool@1.0:acme-work"),
        "{status_text}"
    );
    assert!(
        status_text.contains("soar install other@1.0:soarpkgs"),
        "{status_text}"
    );
}

#[test]
fn profile_test_and_apply_exit_one_on_missing_channels_and_manual_entries() {
    let fx = Fixture::new("profile-exit-codes");
    // required soar channel is absent from `soar repo list -j`
    fx.write_home_file(
        ".config/pantry/profiles/broken.toml",
        "[channels]\nsoar = [\"missing-repo\"]\nfeeds = [\"missing-feed\"]\n",
    );
    let test = fx.run(&["profile", "test", "broken"]);
    assert_eq!(test.status.code(), Some(1), "{}", stdout(&test));
    let text = stdout(&test);
    assert!(
        text.contains("soar missing-repo — NOT configured in soar"),
        "{text}"
    );
    assert!(
        text.contains("feeds missing-feed — NOT a declared feed"),
        "{text}"
    );
    assert!(
        stderr(&test).contains("required channel(s) missing"),
        "{}",
        stderr(&test)
    );

    let show = fx.run(&["profile", "show", "broken"]);
    assert!(show.status.success(), "{}", stderr(&show));
    assert!(stdout(&show).contains("soar missing-repo — NOT configured in soar"));

    // a pin that only apt can satisfy is a manual entry → a live apply exits 1
    fx.write_tool(
        "soar",
        "case \"$1\" in repo) echo '{\"items\":[]}' ;; query) echo '{\"items\":[]}' ;; info) echo '{\"items\":[]}' ;; *) exit 0 ;; esac\n",
    );
    fx.write_tool(
        "dpkg-query",
        "echo 'dpkg-query: no packages found matching' >&2\nexit 1\n",
    );
    fx.write_tool(
        "apt-cache",
        "printf 'aptpkg:\\n  Installed: (none)\\n  Candidate: 1.0\\n'\n",
    );
    fx.write_home_file(
        ".config/pantry/profiles/manual.toml",
        "[pin]\naptpkg = \"1.0\"\n",
    );
    let live = fx.run(&["profile", "apply", "manual"]);
    assert_eq!(live.status.code(), Some(1), "stderr: {}", stderr(&live));
    let err = stderr(&live);
    assert!(err.contains("sudo apt-get install aptpkg=1.0"), "{err}");
    assert!(
        err.contains("partial (manual / unavailable entries remain)"),
        "{err}"
    );
}

#[test]
fn degraded_tools_are_reported_not_read_as_absent() {
    let fx = Fixture::new("degraded");
    // every soar call fails for a real reason (not absence), dpkg-query errors too
    fx.write_tool("soar", "echo 'database error: corrupt' >&2\nexit 2\n");
    fx.write_tool(
        "dpkg-query",
        "echo 'dpkg-query: error: failed to open package info file' >&2\nexit 2\n",
    );
    fx.write_home_file(
        ".config/pantry/profiles/acme.toml",
        "[channels]\nsoar = [\"acme-work\"]\n[pin]\nfoo = \"1.0\"\n",
    );
    fx.write_home_file(
        ".config/pantry/config.toml",
        "[profile]\nactive = [\"acme\"]\n",
    );

    // status: the profile pin reports the probe failures instead of "not installed"
    let status = fx.run(&["status"]);
    let text = stdout(&status);
    assert!(
        text.contains("soar installed state unavailable (soar failed (database error: corrupt))"),
        "{text}"
    );
    assert!(
        text.contains("soar query unavailable (soar failed (database error: corrupt))"),
        "{text}"
    );

    // profile show/test: the required channel is reported unavailable, not "not configured"
    let show = fx.run(&["profile", "show", "acme"]);
    assert!(show.status.success(), "{}", stderr(&show));
    assert!(
        stdout(&show)
            .contains("soar acme-work — unavailable (soar failed (database error: corrupt))"),
        "{}",
        stdout(&show)
    );
    let test = fx.run(&["profile", "test", "acme"]);
    assert_eq!(test.status.code(), Some(1));

    // audit: a failing soar query is reported per item, and a failing dpkg-query is not
    // read as "everything is unowned"
    fs::create_dir_all(fx.home.join("Desktop")).unwrap();
    let app = fx.home.join("Desktop/Bar-1.0.AppImage");
    fs::write(
        &app,
        [b"\x7fELF\x02\x01\x01\x00".as_slice(), b"AI\x02", &[0u8; 16]].concat(),
    )
    .unwrap();
    let audit = fx.run(&["audit"]);
    assert!(audit.status.success(), "{}", stderr(&audit));
    let audit_text = stdout(&audit);
    assert!(
        audit_text.contains(
            "dpkg ownership unavailable (dpkg-query failed (dpkg-query: error: failed to open package info file))"
        ),
        "{audit_text}"
    );
    assert!(
        audit_text
            .contains("availability unavailable (soar query failed (database error: corrupt))"),
        "{audit_text}"
    );
    assert!(
        !audit_text.contains("no recipe — request it"),
        "a failing query must not read as 'no recipe': {audit_text}"
    );
}
