# `pantry` CLI skeleton + `pantry status` (Rust single binary, read-only report)

Status: open
Date: 2026-12-18
Model: flash
Agent/Skill: developer
Project: /development/pantry
Source session: flash (pantry bootstrap, 2026-12-18)

## Task

Start the `pantry` CLI as a single Rust binary and ship **`pantry status`** early: one
read-only report joining the three channels — Soar (release-assets), apt (native), feeds
(third-party apt sources). It reports and delegates; it never resolves.

## Why this model

Greenfield Rust, straightforward exec-and-parse; flash.

## Context gathered

- Repo `/development/pantry` (public, BSD-3-Clause). Design: `docs/plan.md` §1 (three
  channels, one dispatcher, never a resolver). Decisions: `decisions/0001` (Rust single
  binary; `pantry status` early; CI builds x86_64 + aarch64).
- Soar layout on the real machine is its default: `~/.local/share/soar` (bin, db, packages)
  and `~/.config/soar/soar.stav`; `soar` may not be installed yet — report that, don't fail.
  Soar commands: `soar info` (installed), `soar update --check` (would-update), both
  read-only; `soar env` prints paths.
- apt side: `apt list --upgradable` (parse; no root), `dpkg-query` if a package count is
  wanted. Never re-derive dpkg state; never resolve.
- Feeds: the feed definitions do not exist yet (note 06) — for now read
  `/etc/apt/sources.list.d/*.sources` and count/report managed vs unmanaged (a stub the
  feeds note will fill in), or show "feeds: not configured".
- The `~/Apps/apps-manage --check` report is the shape the operator is used to — read it
  for the report tone, but do not integrate `apps-manage`.

## Handoff to flash

1. Cargo project in the repo root (`Cargo.toml`, `src/main.rs`), subcommands:
   `status`, and stubs for `feeds <audit|apply|remove>` and `upgrade` that say
   "not implemented" until notes 06–08. Deterministic, no network, no root, exit 0 when
   things are healthy.
2. `pantry status` output: three sections (Soar: installed / updates available; apt:
   upgradable count + list (trimmed); feeds: state) + a header line with host/arch.
   Missing tools show as "not installed" rather than an error.
3. CI workflow `.github/workflows/release.yaml`: on tag `v*` build
   `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` (or the runner matrix
   ubuntu + ubuntu-24.04-arm) and publish to a GitHub Release; `cargo test` on push.
4. Verify locally with `cargo run -- status` and with the built binary; commit + push.
5. Tick roadmap story 03; `git mv` this note to `handoffs/done/` with `## Result` (the
   binary name, the tag, sample output path if saved in the repo).

**Do not**: read private data, write anything outside the repo/target dir, or touch the
real machine's package state.

## Commit rule

The result is committed **in this repo, one commit per handoff**: the work commit(s) first
(code/docs/packages), then the note move to `handoffs/done/` (with its `## Result`) plus the
roadmap tick as a separate commit — `git commit -m "handoff: 2026-12-18-03-flash-pantry-status done"`. Never squash the
two together and never leave the result uncommitted. Push to `origin main`.
