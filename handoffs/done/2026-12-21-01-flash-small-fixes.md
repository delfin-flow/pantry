# Small-fix batch: settle CLI error/exit-code grammar and clear the Low drift findings

Status: done
Date: 2026-12-21
Model: flash
Project: /development/pantry
Source session: v4-pro (pantry, 2026-12-21)

## Task

Clear the remaining Low-severity findings from `docs/architecture-review.md` in one
surgical pass. Each item is a small, localized change plus a test; none touches the
write path or changes the product shape. Work through them in the order listed, run
`cargo test --offline` and `cargo clippy --offline --all-targets -- -D warnings`
after each, and commit once at the end (or per item — see §Handoff).

## Why this model

Flash is sufficient: every item is a one-to-few-line change with an existing test to
extend or a clear acceptance check, and the current behaviour is already characterised
in `docs/architecture-review.md`. No new design decisions are needed except the two
recorded below (AR-13, AR-17), which are specified here.

## Context gathered

- `docs/architecture-review.md` — findings AR-01, AR-02, AR-06, AR-08, AR-12, AR-13,
  AR-17, AR-18, AR-22, AR-25 (one entry each, with evidence and a proposed fix).
- `docs/cli.md` — the stream/exit-code/error grammar contract (the code currently
  deviates from it on the items below).
- `docs/feeds.md` — documents "exit 0 always" for `feeds audit` (conflicts with AR-17).
- `roadmap/followups/2026-12-19-architecture-review.md` — the work order; tick items
  off as they land.

## Handoff to flash

Fix these, in order:

1. **AR-12 — one error grammar.** `docs/cli.md:11-13` promises `error: …`, then
   `hint: …`, then `usage: …` for usage errors. Today the code is inconsistent:
   - `status extra` → `error:` + `hint:`, no `usage:` (`src/main.rs` `status` arm);
   - `feeds` (missing action) → `error:` + `usage:`, no `hint:` (`src/main.rs`
     `feeds_command` missing-action arm);
   - `feeds audit <extra>` → `error:` + `hint:`, no `usage:`;
   - `feeds apply|remove` arg errors → `error:` + `usage:`, no `hint:`;
   - `upgrade` arg errors → `error:` + `usage:`, no `hint:` (`src/upgrade.rs`).
   Settle one shape for every usage error: `error: <what>`, optional `hint: <next step>`,
   then `usage: <line>`. Align all five sites + the docs wording, and extend the binary
   test `usage_errors_exit_2_on_stderr_without_self_check` (or add cases) to assert the
   presence/absence of `hint:`/`usage:` per the settled rule.

2. **AR-13 — one exit-code rule for bad feed ids.** `feeds apply` with an unknown id
   exits 1; `feeds remove` with an invalid id exits 2. Settle: *invalid id format*
   (fails `valid_feed_id`, `src/feeds.rs`) → exit 2 (usage error); *well-formed but
   unknown id* → exit 1 (lookup miss). Concretely: `apply` should validate the id
   charset first and return 2 for a malformed id before the lookup (mirroring
   `remove`), and keep 1 for "unknown feed". Add a test for both paths in `apply`
   and `remove`.

3. **AR-22 — `--`/`--help` consistency.** `--help`/`-h` is only recognised as the first
   argument after a subcommand (`pantry upgrade --yes --help` currently fails as
   "unknown option"); `--` is accepted by `feeds apply|remove` but not `upgrade`/`feeds
   audit`. Either make `--help`/`-h` (and `--`) work in any position across
   `status`/`feeds`/`upgrade` and their actions, or scope `docs/cli.md` to the supported
   positions. Prefer making them work in any position (it is the least surprising and
   matches `docs/cli.md:22`). Add tests.

4. **AR-18 — shell-quote the revert command.** `revert_remove_command`
   (`src/feeds.rs`) interpolates `saved`/`original` paths into `sudo mkdir -p … && sudo
   cp …` unquoted; a `PANTRY_BACKUP_DIR` with a space breaks the printed command.
   Single-quote both interpolated paths. Add a unit test with a space in the path.

5. **AR-06 — remove parser `unwrap()`.** `TomlParser::parse_basic` and
   `parse_multiline_basic` (`src/feeds.rs`) call `.chars().next().unwrap()`. Replace
   with `let Some(ch) = … else { return Err("unterminated string".into()) }` (and the
   equivalent for multiline). No behaviour change; clippy stays clean.

6. **AR-08 — strict base64.** `base64_decode` (`src/pgp.rs`) stops at `=` without
   checking input length mod 4 or non-zero trailing bits. Validate the decoded length
   is a multiple of 4 (before padding) and that the unused low bits of the final
   quantum are zero; add malformed-armor tests in `src/pgp.rs`.

7. **AR-01 — pin locale for `soar`.** `status.rs` runs `soar` with `locale_c = false`
   while `apt`/`dpkg-query` pass `LC_ALL=C`. The parsers assume fixed English output.
   Pass `locale_c = true` for the three `soar` invocations in `soar_section()` /
   `soar_installed_count_json()`, or document in a comment that `soar` is locale-stable
   and why. Prefer passing `true`.

8. **AR-02 — sort the report lists.** `parse_soar_updates` / `parse_apt_upgradable`
   preserve delegated-tool order and `status` prints them unsorted. Sort by name before
   printing (and add/adjust a test) so byte output is stable for a given host state.

9. **AR-17 — audit exit code on a broken registry.** `feeds::audit()` (`src/feeds.rs`)
   prints `error:` and still returns `ExitCode::SUCCESS` when `audit_report()` fails.
   Return `ExitCode::from(1)` on a definitions failure (a successful report stays 0),
   and update the "exit 0 always" wording in both the module doc comment (`src/feeds.rs`
   top) and `docs/feeds.md`. Add a test.

10. **AR-25 — record the Pi OS in a decision.** Add `decisions/0006-pi-target-os.md`:
    the aarch64 validation target is Debian GNU/Linux 13 trixie (`rasptv`), superseding
    decision 0001's "Raspberry Pi OS arm64" line (revise-via-later-decision rule). Add
    one line to `decisions/INDEX.md`.

11. **N-02 — backup-root stamp collision (new, Low).** `backup_root()`
    (`src/feeds.rs`) names the dir `feeds-{unix_seconds}`; two `feeds apply` calls in
    the same second share the dir and the second `MANIFEST.txt` write overwrites the
    first. Add the process id (or a monotonic counter) to the stamp, or append to the
    manifest instead of overwriting. Add/adjust the backup test.

12. **N-03 — status feeds exit-code consistency (new, Low).** `status::run()` sets
    `healthy` from `soar_section()`/`apt_section()` but `feeds_section()` returns
    nothing, so a broken feed registry never makes `pantry status` exit 1 while a
    broken soar/apt does. Either make a definitions failure set `healthy = false`, or
    document in `docs/cli.md` that the feeds section is best-effort and never affects
    the exit code. Prefer documenting it (feeds is deliberately the least-critical
    channel).

When done: tick the corresponding items in
`roadmap/followups/2026-12-19-architecture-review.md`, run the full check
(`cargo test --offline` + `cargo clippy --offline --all-targets -- -D warnings`), and
note any item you judged differently and why in `## Result`.

Not in scope here (separate notes): AR-21 (CI pinning), AR-16 (apply atomic write),
AR-04 (soar JSON count scanner). AR-05 (typed error enum) is **deliberately deferred** — it is a speculative
refactor the review itself judged "acceptable at the CLI edge today; fix if parsers
grow"; do not action it in this pass.

## Result

All 12 items in the note are landed in commit `3fca57d` (`fix: clear Low drift findings and
settle CLI error grammar`):

- AR-12 one usage-error grammar (`error:`, `hint:`, `usage:`) across all five sites, docs +
  binary tests; unknown command/action also end with `usage:`.
- AR-13 invalid feed id → exit 2, well-formed unknown id → exit 1 in both `apply` and
  `remove` (remove now loads the registry for the lookup-miss path; the existing `--` remove
  test uses a declared `-selftest` feed).
- AR-22 help flags work before `--` in any position; `--` accepted across `status`, `feeds`
  actions and `upgrade`; unit + binary tests.
- AR-18 revert paths shell single-quoted; AR-06 parser `unwrap()` removed; AR-08 strict
  base64 length/padding/trailing-bit validation with malformed-armor tests.
- AR-01 all `soar` invocations use `LC_ALL=C`; AR-02 report lists sorted by name.
- AR-17 `feeds audit` exits 1 on a definitions failure (0 on a report), docs updated.
- AR-25 decision 0006 records Debian 13 trixie on `rasptv` and supersedes decision 0001's
  stale Pi OS line.
- N-02 default backup dirs include pid + per-process sequence; N-03 documented as
  best-effort in `docs/cli.md` with a code comment.

Not actioned per the note: AR-21, AR-16, AR-04 and the deliberately deferred AR-05.
Verification: `cargo test --offline` (43 unit + 10 binary tests pass) and
`cargo clippy --offline --all-targets -- -D warnings` (clean).

Output location: `/development/pantry` commit `3fca57d` — `src/main.rs`, `src/feeds.rs`,
`src/status.rs`, `src/upgrade.rs`, `src/pgp.rs`, `tests/cli.rs`, `docs/cli.md`,
`docs/feeds.md`, `decisions/0006-pi-target-os.md`, `decisions/INDEX.md`,
`roadmap/followups/2026-12-19-architecture-review.md` (no `/tmp` artifacts).

Usage: 2362737 tokens total; $0.093672
