# Dispatcher `pantry upgrade` + arm/Pi validation

Status: open
Date: 2026-12-18
Model: flash
Agent/Skill: developer
Project: /development/pantry
Source session: flash (pantry bootstrap, 2026-12-18)

## Task

Finish the dispatcher: `pantry upgrade` (hands each channel to its owner — Soar, apt) and
the `pantry feeds …` subcommand wiring; then validate the arm side: the aarch64 release
binaries, the Pi (Raspberry Pi OS arm64, headless over SSH).

## Why this model

Thin glue on already-built pieces; flash.

## Context gathered

- Repo `/development/pantry`; `pantry` CLI from notes 03 (status), 06 (feeds audit),
  07 (feeds apply/remove). Design: `docs/plan.md` §1 ("pantry is a reporter and a thin
  dispatcher, never a resolver").
- `pantry status` = the read-only report; `pantry upgrade` delegates:
  - release-assets: run `soar update` (do not re-resolve anything),
  - apt-native: `apt-get upgrade` exec'd (with a prompt/`--yes` option), never re-derived,
  - feeds: `pantry feeds audit` state, apply only on request.
  Print a short summary; exit with a non-zero code if a delegate failed.
- arm (`decisions/0001`): CI builds the `pantry` binary for x86_64 **and aarch64**; the repo
  may be pulled to the Pi too. Target on the Pi: **Raspberry Pi OS arm64, headless via
  SSH**; the owner will confirm the exact architecture later, so check the Pi's
  `uname -m` / `/proc/cpuinfo` when it is reachable and record it, don't assume.
- The Pi also consumes the Soar repo's aarch64 entries: packages whose upstream has no
  arm64 asset (`arduino-ide`, maybe `pinta`) are simply absent there — confirm
  `soar install <name>` reports "not available" rather than failing.
- SSH hosts in `~/.ssh/config` include `rasptv` / `rasptv-headless` (0.96/0.97) — the
  operator said the Pi check comes later; if no Pi is reachable, mark that part as
  deferred in the Result instead of guessing.

## Handoff to flash

1. Implement `pantry upgrade` + wire `pantry feeds` (audit/apply/remove) and `--version`;
   tests for the delegation decisions (which command runs for which channel).
2. Commit + push; make a tagged release `v0.x` with x86_64 + aarch64 binaries attached.
3. Verify the release binary on this machine (x86_64). If the Pi is reachable via the SSH
   aliases: confirm arch, pull the repo, run `pantry status` (read-only) there and record
   the result; if not, say so plainly.
4. Document the install step for the Pi in `README.md` (one line, the binary asset name).
5. Tick roadmap story 08; `git mv` this note to `handoffs/done/` with `## Result`.

## Commit rule

The result is committed **in this repo, one commit per handoff**: the work commit(s) first
(code/docs/packages), then the note move to `handoffs/done/` (with its `## Result`) plus the
roadmap tick as a separate commit — `git commit -m "handoff: 2026-12-18-08-flash-dispatcher-upgrade-arm done"`. Never squash the
two together and never leave the result uncommitted. Push to `origin main`.
