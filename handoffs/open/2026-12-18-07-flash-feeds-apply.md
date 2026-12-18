# Feeds — `pantry feeds apply` / `remove` (the write path, backed up)

Status: open
Date: 2026-12-18
Model: flash
Agent/Skill: developer
Project: /development/pantry
Source session: flash (pantry bootstrap, 2026-12-18)

## Task

Implement the feed write path in the `pantry` CLI: `pantry feeds apply <id>` and
`pantry feeds remove <id>` — the only custom engine pantry owns. Writes are scoped,
backed up first, and revertible.

## Why this model

Mechanical file writes, fully specified in `docs/plan.md` §5 — flash. Headless: no sudo.

## Context gathered

- Repo `/development/pantry`; CLI skeleton (note 03); feed definitions + audit (note 06).
- Design (`docs/plan.md` §5):
  - `apply <id>`: write `/etc/apt/sources.list.d/pantry-<id>.sources` (deb822: `Types`,
    `URIs`, `Suites`, `Components`, `Architectures`, `Signed-By`) +
    `/etc/apt/keyrings/pantry-<id>.asc` (the vendor key from the feed definition), then
    `apt-get update` (report the result; do not hide failures).
  - `remove <id>`: delete **only** the two files pantry wrote for that id; never claim to
    uninstall dpkg packages (they stay, they just stop receiving updates).
  - Dual-key rotation window: a feed definition may list old + new fingerprints; if the
    vendor rotated first and the new one is not reviewed, `apt-get update` fails closed —
    say so.
  - Paid / licence-gated feeds (`paid = true` in the definition) require an explicit
    `--allow-paid` (or per-feed flag) — never enabled by default.
- **Authorisation (owner, 2026-12-18)**: alter/test files only after backing them up;
  revertible and safe changes are authorised. Back up to
  `/development/pantry/backups/2026-12-18-feeds/` (or `<stamp>/`), keep a manifest, print
  the revert command.
- Root: writing `/etc` needs root in production. **This run does not invoke sudo** — the
  write path is implemented and dry-run only; the live apply is the owner's manual step.
  Never write the global keyring.
- Machine: MX Linux 25.3; Docker already has its own apt source configured — a
  `pantry feeds apply docker` must not duplicate or break an existing working source (check
  first; if present unmanaged, report and stop rather than overwrite).
- Microsoft Edge is the free example to apply for real: install its feed, `apt-get update`,
  `apt-cache policy microsoft-edge-stable` (report what is offered; do not install the
  browser unless the owner asks).

## Handoff to flash

**No sudo in this run.** The owner does not hand over sudo to a headless run. Implement the
write path and its tests and verify with `--dry-run` only — do **not** run `sudo`, do not
write `/etc`, do not run `apt-get update`. The live `pantry feeds apply` on the real machine
is a later manual step the owner runs himself; record in `## Result` the exact command and
backup/revert path for it.

1. Implement `apply`/`remove` with a `--dry-run` (prints the two files' content and the
   commands) — dry-run first on the real machine, then the real apply after backups.
2. Tests: fixture-based for the deb822 rendering and the remove-scope check (only the two
   files). `cargo test`, commit, push, release.
3. `--dry-run` on the real machine only (prints the two files' content and the commands
   that *would* run). Do not apply anything; record the prepared dry-run output and the
   manual apply command in the Result.
4. Leave the revert command (the removal of the two files) in the Result.
5. Tick roadmap story 07; `git mv` this note to `handoffs/done/` with `## Result`.

## Commit rule

The result is committed **in this repo, one commit per handoff**: the work commit(s) first
(code/docs/packages), then the note move to `handoffs/done/` (with its `## Result`) plus the
roadmap tick as a separate commit — `git commit -m "handoff: 2026-12-18-07-flash-feeds-apply done"`. Never squash the
two together and never leave the result uncommitted. Push to `origin main`.
