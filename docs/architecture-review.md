# Architecture review — drift audit against the engineering + methodology workspaces

- **Date:** 2026-12-19
- **Scope:** the `pantry` repository at `904b84a` (`v0.3.6`) plus this session's fixes
  (story 10). Read-only audit of the guidelines: engineering `WORKSPACE.md`,
  `rust_development_guidelines.md`, `cli_first_guidelines.md`,
  `technology_selection_guidelines.md`, `development_process_guidelines.md`,
  `package_management_guidelines.md`; methodology `WORKSPACE.md`,
  `project_structure_guidelines.md`, `git_commit_conventions.md`,
  `icm_mwp_guidelines.md`, `software_development_style_guides.md`.
- **Method:** source read + `cargo test --offline` (37 passed) +
  `cargo clippy --offline --all-targets -- -D warnings` (clean after this session's fixes).
  No network, no sudo; CI workflows were read, not executed.
- **Legend:** verdict = *compliant* · *drift* · *justified deviation (decision NNNN)*.
  Severity = *High* · *Medium* · *Low* · *Info*. Each finding has an ID (`AR-NN`); the
  actionable ones are queued in `roadmap/followups/2026-12-19-architecture-review.md`.

## Verdict summary

| Question | Verdict | Findings |
|---|---|---|
| Determinism & offline-first (inv. 1–2) | largely compliant | AR-01, AR-02, AR-03 |
| Type safety & parse-don't-validate (inv. 3) | drift (bounded parsers; fragile JSON probe dropped in follow-up) | AR-04 – AR-08 |
| Privacy & sovereignty (inv. 4–5) | compliant, recorded as decision 0003 | AR-09 |
| Testability & contract first (inv. 6, 9) | drift — good unit contracts; binary/E2E tests and upgrade stream fixed in follow-up, grammar mismatches remain | AR-10 – AR-14 |
| Entry before machinery (inv. 10) | compliant | AR-15 |
| Error handling & degradation | largely compliant; partial-write + audit-exit gaps | AR-16 – AR-19 |
| Minimalism & dependency isolation (inv. 7–8) | compliant locally; CI unpinned | AR-20, AR-21 |
| CLI-first conventions | mostly compliant; `--` / `--help` scope + upgrade stream | AR-11, AR-22, AR-23 |
| Methodology conformance | compliant after this run's fixes; two residual docs drifts | AR-24 – AR-26 |

## 1. Determinism & offline-first (engineering inv. 1–2)

- **AR-01 — Low, drift — `soar` is not run under a pinned locale.** `status.rs:107,142,311`
  invoke `soar` with `locale_c = false`, while `apt` (`:179`) and `dpkg-query` (`:191`) pass
  `LC_ALL=C` (`status.rs:62-66`). The parsers depend on fixed English-shaped output
  (`" -> "`, `": "`, `"[upgradable from:"`), so a localized soar/apt could change the
  report. *Fix:* pass `locale_c = true` for all delegated tool invocations (or state that
  soar is locale-stable and why).
- **AR-02 — Low, drift — report ordering is inherited from the delegated tools.**
  `parse_soar_updates` and `parse_apt_upgradable` preserve tool order; `status` prints them
  unsorted (`status.rs:157-169, 201-213`). For identical host state and tool versions the
  output is stable in practice, but byte-stability is not enforced by the code. *Fix:* sort
  by name before printing (and add a test), or document the inherited order as intended.
- **AR-03 — Info, compliant — offline and deterministic otherwise.** No network API exists
  in `src/` (no `http`, socket, or fetch code; `Command::new` only for local `soar`, `apt`,
  `apt-get`, `dpkg-query` in `status.rs:62`, `upgrade.rs:127`). `SystemTime::now()` appears
  only in `backup_root` (`feeds.rs:897-909`) for the backup directory name, never in a
  report. File reads are sorted (`feeds.rs:575,786,1273`; `status.rs:289-290`), feeds are
  sorted by id (`feeds.rs:602,631`), unmanaged sources group in a `BTreeMap`
  (`feeds.rs:1421,1556`). `PANTRY_FEEDS_DIR` / `PANTRY_BACKUP_DIR` and cwd feed discovery
  are intentional host-state inputs documented in `docs/feeds.md`.

## 2. Type safety & parse-don't-validate (engineering inv. 3, Paradigms; rust guideline)

- **AR-04 — Medium, drift (resolved in follow-up) — the soar JSON fallback is a substring count, not a parse.** *Resolved:* upstream soar v0.15.0 fixed `soar info --count` (pkgforge/soar commit `3c9a7b3`), so `parse_soar_json_count` and its `soar_installed_count_json` caller were deleted; `pantry status` now reads `--count` directly and reports unavailable on failure. Original finding: `parse_soar_json_count` (`status.rs:321-326`) checked for `"items"` and counted occurrences of `"installed_path"`; a string value or nested object containing that literal would over-count, and truncation/garbage after `"items"` was not detected.
- **AR-05 — Low, drift — stringly-typed error paths.** Parsers and commands return
  `Result<_, String>` (`feeds.rs:52`, `pgp.rs:10`, `upgrade.rs:63`, `main.rs:146`), against
  the rust guideline's "proper error types" and the style guide's "errors are data".
  Acceptable at the CLI edge today; *fix if parsers grow:* a typed error enum with
  `Display`, keeping the `error:`/`hint:` rendering at the surface.
- **AR-06 — Low, drift — unchecked `unwrap()` in production parser code.**
  `feeds.rs:372,397` call `.chars().next().unwrap()` inside the TOML string readers. The
  loop condition makes it safe, but the invariant is implicit. *Fix:* `let Some(ch) = …
  else { return Err(...) }` (or `?`), removing the panic path from the parser.
- **AR-07 — Info, compliant — the parsers validate into typed values and fail closed.**
  `FeedDef::parse` (`feeds.rs:49-151`) rejects unknown fields (`:53-70`), validates the id
  charset (`:75-86`), URI scheme and whitespace (`:88-96`), booleans and arrays
  (`:97-120,203-227`), normalizes 40-hex fingerprints (`:153-164`) and requires every
  declared fingerprint to exist in the committed key material (`:122-139`). The TOML subset
  parser rejects table headers, duplicate keys and trailing characters (`:477-525`). Apt
  sources parse into typed `SourceStanza` (`feeds.rs:637-748`). `pgp.rs` bounds-checks every
  OpenPGP length header and rejects non-v4/unsupported packets with errors; no `gpg` and no
  network. `unreachable!()` appears only in a test (`feeds.rs:1844`).
- **AR-08 — Low, drift — permissive base64 decoding in the key reader.**
  `pgp.rs:83-112` stops at `=`, does not check input length mod 4 or non-zero trailing bits,
  so malformed armor can decode to bytes instead of being rejected. Fingerprints still come
  from the decoded bytes, so this is hygiene rather than a trust break. *Fix:* validate
  length/padding and trailing bits; add malformed-armor tests.

## 3. Privacy & sovereignty (engineering inv. 4–5)

- **AR-09 — Info, compliant — zero third-party dependencies, no telemetry, recorded as
  decision 0003.** `Cargo.toml` has an empty `[dependencies]`; `Cargo.lock` contains only
  `pantry`; the binary reads only `/etc/apt/*`, `/etc/hostname` (`status.rs:43-54`) and the
  embedded/discovered feed definitions, and executes only local channel owners. No network
  code, no analytics. Decision `0003-zero-third-party-dependencies.md` makes the std-only
  stance explicit and binds the deferred `--json` work to hand-emitted escaping.

## 4. Testability & contract before implementation (engineering inv. 6, 9)

- **AR-10 — Medium, drift (resolved in follow-up) — no binary-level / end-to-end contract tests.** *Resolved:* `tests/cli.rs` added (7 binary tests: help/version cleanliness, usage-error exit 2, feeds audit stdout + self-check exemption, dry-run apply/remove side-effect freedom, `--`, upgrade dry-run/live stream separation). Original finding: 37 tests
  (`feeds` 17, `main` 6, `status` 6, `pgp` 4, `upgrade` 4) cover parsing, rendering
  (`Signed-By` scoping, `render_sources`), removal scope (`remove_managed`), audit
  anomalies/duplicates, health warnings, key parsing and delegation plans. There is no
  `tests/` directory and no test drives the built binary, so the CLI contract in
  `docs/cli.md` — exit codes 0/1/2, stdout vs stderr separation, self-check suppression,
  dry-run side-effect freedom — is not asserted end-to-end (project structure guideline §7:
  binary/E2E tests belong in Cargo `tests/`). *Fix:* `tests/cli.rs` using
  `env!("CARGO_BIN_EXE_pantry")` with temp `PANTRY_BACKUP_DIR` / `PANTRY_FEEDS_DIR`.
- **AR-11 — Medium, drift (resolved in follow-up) — live `pantry upgrade` wrote the feeds
  audit to stdout.** *Resolved:* `feeds::audit_report()` returns the report and
  `upgrade::emit_feeds_audit` sends it to stdout only in dry-run, stderr when live; covered
  by unit + binary tests (`upgrade_live_keeps_the_feeds_audit_off_stdout`). Original
  finding: `upgrade::run` called `crate::feeds::audit()`, which `print!`d the report to
  stdout, violating `docs/cli.md:6-9`.
- **AR-12 — Low, drift — the documented error grammar is not applied uniformly.**
  `docs/cli.md:11-12` promises `error: …`, then `hint: …`, then a `usage:` line for usage
  errors. In code: `status extra` prints error + hint, no usage (`main.rs:160`); missing
  `feeds` action prints error + usage, no hint (`main.rs:215-216`); `feeds apply|remove`
  argument errors print error + usage, no hint (`main.rs:245-246,259-260`); `upgrade`
  argument errors print error + usage, no hint (`upgrade.rs:164-165`). *Fix:* settle one
  grammar (every usage error: `error:`, optional `hint:`, `usage:`) and align code + docs.
- **AR-13 — Low, drift — exit-code classification differs between `feeds apply` and
  `feeds remove` for bad ids.** `apply` with an unknown id exits 1 (`feeds.rs:1028-1030`);
  `remove` with an invalid id exits 2 (`feeds.rs:1180-1181`). Both are user-supplied
  arguments. *Fix:* classify user-input validation as usage error 2 in both (or document
  1 as deliberate for unknown feed, consistently); add a test.
- **AR-14 — Info, compliant — contracts exist and `--json` is correctly blocked on a
  decision.** `docs/cli.md`, `docs/feeds.md`, `docs/upgrade.md` are each the single
  authority for their surface and match the code except for AR-11/AR-12/AR-13/AR-22.
  The deferred `--json` work is explicitly waiting on a schema decision
  (`roadmap/followups/2026-12-19-cli-output.md`), satisfying inv. 9.

## 5. Entry before machinery (engineering inv. 10)

- **AR-15 — Info, compliant.** No configuration is needed to get a first win: no-argument
  `pantry` and `--help` print usage with exit 0; `pantry status` runs one read-only command
  and degrades visibly (`not installed`, `unavailable (...)`); help on every subcommand is
  side-effect free and suppresses the self-check (`main.rs:117-136`); machinery (feed
  registry, backups, `PANTRY_*` overrides) is only revealed when a feed action or an audit
  is run.

## 6. Error handling & degradation (style guide §7, rust guideline)

- **AR-16 — Low, drift — `feeds apply` has no rollback on a partial write.**
  `apply` backs up and writes the key first, then the sources file (`feeds.rs:1086-1101`);
  if the second write fails, the key remains written with no source file and no automatic
  restore (backups exist, and the error reports the backup path only via the manifest).
  *Fix:* write via temp + rename, or on failure remove/restore the files written so far and
  say so in the error; add a failure-path test.
- **AR-17 — Low, drift — `feeds audit` exits 0 after a definitions error.** On
  `load_definitions` failure it prints `error: …` and returns `SUCCESS` (`feeds.rs:1628-1635`).
  `docs/feeds.md` documents "exit 0 always", but that conflicts with the CLI map (`1`
  operation failed) for a broken/unreadable registry — scripts cannot detect the failure.
  *Fix:* either return 1 on a definitions failure (keeping 0 for a successful report) and
  update `docs/feeds.md`, or state explicitly that audit is best-effort 0.
- **AR-18 — Low, drift — revert commands are not shell-quoted.**
  `revert_remove_command` (`feeds.rs:988-1005`) interpolates paths directly into `sudo cp
  …`; a `PANTRY_BACKUP_DIR` containing spaces breaks the printed command. *Fix:*
  single-quote the interpolated paths.
- **AR-19 — Info, compliant — degradation paths are explicit and the warning is gone.**
  Missing `soar`, `apt-get`, `dpkg-query` map to `NotFound` →
  `not installed`/`skipped` (`status.rs:91,112,147,180`; `upgrade.rs:139`); a delegate's
  non-zero exit maps to `FAILED (...)` and exit 1 (`upgrade.rs:191-200,207-211`) while
  missing owners do not fail the run; no production `panic!`. The `HELP_UPGRADE` warning is
  fixed in this run: `main.rs:74` now owns the single constant and `upgrade.rs:158` prints
  it (`subcommand_help_is_ok` covers `upgrade --help`), and `cargo clippy -- -D warnings`
  is clean after test-lint fixes in `feeds.rs`.

## 7. Minimalism & dependency isolation (engineering inv. 7–8)

- **AR-20 — Info, compliant locally.** Zero crates (`Cargo.toml`, `Cargo.lock`), lockfile
  committed, `cargo test --offline` and `cargo clippy --offline --all-targets -- -D warnings`
  pass, no global installs, single static-binary release; CI uses `cargo --locked`
  (`release.yaml:27,30,62`). README installs the released binary without package-manager
  scripts.
- **AR-21 — Medium, drift — CI inputs are not pinned/verified.**
  `.github/workflows/metadata.yaml:30,55` download the *nightly* `soar` binary with `curl`
  and no checksum verification; `release.yaml:24,52` use `dtolnay/rust-toolchain@stable`
  (floating Rust version, no `rust-toolchain.toml`); actions are pinned to major tags
  (`actions/*@v6`/`@v7`) rather than commit SHAs; runner tool packages come from unpinned
  `apt-get install` on `ubuntu-latest`/`ubuntu-24.04-arm`. This is a reproducibility and
  supply-chain risk for the signed-channel pipeline (network-bound to fix). *Fix:* pin soar
  to a named release/commit with a verified SHA-256, add `rust-toolchain.toml`, pin actions
  by SHA.

## 8. CLI-first conventions (cli_first guideline, docs/cli.md)

- **AR-22 — Low, drift — `--` and `--help` handling is inconsistent across subcommands.**
  `docs/cli.md:22` states `--` ends option parsing, but only `feeds apply|remove` accept it
  (`main.rs:282-289`); `pantry upgrade --` is rejected as an unknown option
  (`upgrade.rs:63-73`). Help flags are recognised only as the first argument after the
  subcommand: `pantry feeds apply demo --help` is rejected as an unknown option
  (`main.rs:238-241`), and `pantry feeds help` is not accepted although root, `status` and
  `upgrade` accept `help`. *Fix:* consistently accept `--` (and `--help` anywhere, or scope
  the docs to the supported position) across subcommands; add tests.
- **AR-23 — Info, compliant — the rest of the CLI surface follows the house rules.**
  Per-subcommand help is wired (and tested in `main.rs:341-354`); `--version`/`-V` exist;
  `--dry-run` is genuinely side-effect free (`feeds.rs:1059-1080`, `feeds.rs:1146-1155`,
  `upgrade.rs:118-122`); unknown command/action offer a did-you-mean within edit distance 2
  (`main.rs:176-182,187-210,266-277`); SIGPIPE is reset so piped output ends quietly
  (`main.rs:81-99`); mutator output goes to stderr (except AR-11); the one-line self-check
  goes to stderr and is suppressed on help/version/usage errors/`feeds audit`
  (`main.rs:102-136`). No daemon/single-instance split is warranted (no background
  service), which the guideline allows.

## 9. Methodology conformance (methodology workspace, project structure, ICM/MWP)

- **AR-24 — Info, compliant after this run's fixes.** README refreshed in place for
  `v0.3.6` (43 lines, ≤ 80); AGENTS.md corrected (stale `pkg.toml` → `package.stav` +
  `<version>.pin.stav` per decision 0002; commit grammar; 58 lines); roadmap has story 10
  and links both follow-up files; `docs/index.md` indexes this review and declares
  `docs/plan.md` the proposal equivalent (no duplicate `proposal.md`; §2–§3 carry the
  decision-0002 amendment pointer); `decisions/INDEX.md` has one line per entry (0003,
  0004 added); all nine done handoff notes carry `## Result` and are referenced by the
  roadmap table; note 10 moves to `handoffs/done/` on completion. `researches/` is absent
  and lazily created when needed (permitted).
- **AR-25 — Low, drift — decision 0001's Pi OS line is stale.** Decision 0001 declares the
  Pi target "Raspberry Pi OS arm64", while the 2026-12-18 validation established
  Debian GNU/Linux 13 trixie on `rasptv` (`docs/index.md` "not Raspberry Pi OS as previously
  assumed"). No later decision supersedes that line. *Fix:* add a short decision entry (or
  supersede the line in a new decision, per the revise-via-later-decision rule) recording
  Debian 13 trixie arm64.
- **AR-26 — Low, drift (resolved forward) — commit grammar.** `AGENTS.md` and
  `git_commit_conventions.md` asked for `feat (NN)`/`fix (NN)`, while history since
  `v0.2.x` uses unnumbered `fix:`/`style:`/`feat:`/`chore:`/`docs:` for post-story passes.
  Decision `0004-commit-grammar.md` fixes the forward rule (story deliveries numbered from
  10; non-story changes unnumbered; handoff completion `handoff: <slug> done`) and
  `AGENTS.md` now matches it; history is not rewritten.

## Not verified / limitations of this run

- CI workflows were read, not executed (offline, low-bandwidth mode); AR-21 is a static
  finding.
- No live `pantry` run against the workstation's `/etc/apt` was made in this audit
  (read-only inspection only); the recorded `docs/*-sample.txt` outputs predate this
  session and were not regenerated.
- The deferred `--json` and `--quiet`/`--verbose` items remain as recorded in
  `roadmap/followups/2026-12-19-cli-output.md` (not implemented here).
