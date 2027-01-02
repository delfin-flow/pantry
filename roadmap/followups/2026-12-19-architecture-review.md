# Follow-up — architecture review items (2026-12-19)

- **Status:** closed 2026-12-24 — every finding is delivered except AR-05, which is not
  planned. The original audit file (`docs/architecture-review.md`) was removed 2027-01-02;
  the `AR-NN` findings were re-audited in the 2027-01-02 review (local `reviews/`) and the
  remaining ones folded into decisions 0017–0023.
- **Trigger:** story 10 architectural drift audit against the engineering + methodology
  workspaces. Fixed in story 10: `HELP_UPGRADE` wiring/clippy clean, README/AGENTS/docs
  refresh, proposal-equivalence decision, std-only decision (0003), commit grammar
  (decision 0004), roadmap row.

## Done (follow-up pass)

- [x] **AR-21 (Medium)** — fixed: `metadata.yaml` builds soar from nightly commit
  `d067b33` after verifying the source archive SHA-256; `rust-toolchain.toml` pins Rust
  1.100.1 plus both musl targets; all GitHub Actions pinned by commit SHA; runners pinned
  to `ubuntu-24.04`/`ubuntu-24.04-arm`.
- [x] **AR-11 (Medium)** — fixed: `feeds::audit_report()` + `upgrade::emit_feeds_audit`;
  live upgrade writes the feeds audit to stderr, dry-run to stdout; unit + binary tests.
- [x] **AR-10 (Medium)** — fixed: `tests/cli.rs` added — 7 binary/E2E contract tests
  (help/version clean streams, usage-error exit 2, feeds audit stdout + self-check
  exemption, dry-run apply/remove side-effect freedom, `--`, upgrade dry-run/live stream
  separation).
- [x] **AR-12 (Low)** — fixed: one usage-error grammar (`error:`, `hint:`, `usage:`) across
  `status`, `feeds` actions and `upgrade`; `docs/cli.md` aligned; binary tests assert the
  order and presence.
- [x] **AR-13 (Low)** — fixed: malformed feed id → exit 2 (usage), well-formed unknown id →
  exit 1 (lookup miss) in both `feeds apply` and `feeds remove`; binary tests cover both.
- [x] **AR-22 (Low)** — fixed: `--help`/`-h` work before `--` in any position across
  `status`/`feeds`/`upgrade`/actions; `--` accepted by `status`, `feeds audit`, `upgrade`
  as well as `feeds apply|remove`; unit + binary tests.
- [x] **AR-18 (Low)** — fixed: printed revert paths are shell single-quoted (including
  `mkdir -p`), with a space-in-path unit test.
- [x] **AR-17 (Low)** — fixed: `feeds audit` exits 1 when definitions fail, 0 on a report;
  module doc + `docs/feeds.md` updated; binary test.
- [x] **AR-06 (Low)** — fixed: `TomlParser::parse_basic` / `parse_multiline_basic` use
  `let Some(ch) = … else` instead of `unwrap()`.
- [x] **AR-08 (Low)** — fixed: `base64_decode` validates length mod 4, padding placement and
  zero trailing bits; malformed-armor tests added.
- [x] **AR-01 (Low)** — fixed: all three `soar` invocations run with `LC_ALL=C`.
- [x] **AR-02 (Low)** — fixed: `parse_soar_updates` / `parse_apt_upgradable` sort by name;
  unit test covers unsorted tool output.
- [x] **AR-25 (Low)** — fixed: decision
  `decisions/0006-pi-target-os.md` records Debian GNU/Linux 13 trixie on `rasptv` and
  supersedes decision 0001's stale Pi OS line; index updated.
- [x] **N-02 (new Low)** — fixed: default backup dir includes pid + per-process sequence
  (`feeds-<epoch>-<pid>-<n>`) so same-second invocations do not share a manifest; unit test.
- [x] **N-03 (new Low)** — documented: `docs/cli.md` states `status`'s feeds section is
  best-effort and never changes the exit code; code comment added.
- [x] **AR-16 (Low)** — fixed: `feeds apply` stages both files as temp files in their target
  directories and renames them into place; a second-rename failure restores the first file
  from the backup (or removes it if new) and the error names the restore and backup manifest.
  Failure-path unit tests added; `docs/feeds.md` updated.
- [x] **AR-04 (Low)** — fixed: upstream soar v0.15.0 fixed `soar info --count` (`3c9a7b3`),
  so `parse_soar_json_count` / `soar_installed_count_json` were deleted and `pantry status`
  reads `soar info --count` directly (unavailable on failure); `docs/index.md` updated
  (the architecture-review note was removed 2027-01-02; the finding is recorded here).

## Not planned

- **AR-05 (Low)** — typed error enum: the review judged the current `Result<_, String>`
  acceptable at the CLI edge; trigger to revisit = the parsers grow. No code change.

## Not in this queue

- `--json` / `--quiet` / `--verbose` — tracked in
  `roadmap/followups/2026-12-19-cli-output.md`.
