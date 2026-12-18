# Dispatcher `pantry upgrade` + arm/Pi validation

Status: done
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

## Result

Done. `pantry` v0.2.0 is released with the upgrade dispatcher and aarch64 validation.

- **Code**: `src/upgrade.rs` implements `pantry upgrade [--yes] [--dry-run]` — delegates
  release-assets to `soar update --no-color --no-progress` and apt-native to
  `apt-get upgrade` (plus `-y` with `--yes`), audits feeds read-only (`pantry feeds audit`)
  and never applies them, prints a per-channel summary, skips missing owners, and exits 1
  when a delegate fails. `src/main.rs` wires `upgrade` alongside `feeds audit|apply|remove`
  and `--version`; `Cargo.toml`/`Cargo.lock` bumped to `0.2.0`.
- **Tests**: 28 pass (`cargo test --locked --all-targets`); new `upgrade` tests cover which
  command runs for each channel, `--yes` affecting only apt, flag parsing, and exit-status
  mapping.
- **Docs**: `docs/upgrade.md` + `docs/upgrade-sample.txt` (x86_64 dry-run),
  `docs/pi-status-sample.txt` (Pi status), `docs/index.md`, and the Pi install line in
  `README.md` naming the `pantry-aarch64-linux` asset.
- **Release**: tag `v0.2.0`, CI
  https://github.com/delfin-flow/pantry/actions/runs/50379597264 succeeded (test, x86_64 +
  aarch64 musl builds, publish); release
  https://github.com/delfin-flow/pantry/releases/tag/v0.2.0 has `pantry-x86_64-linux` and
  `pantry-aarch64-linux` (+ `.sha256`). Downloaded assets: checksums OK; x86_64 is
  static-pie, `--version` → `pantry 0.2.0`, `upgrade --dry-run` exits 0; aarch64 is
  statically linked ELF ARM aarch64.
- **Pi (`rasptv`)**: reachable; confirmed `aarch64`, Raspberry Pi 4 Model B, Debian
  GNU/Linux 13 (trixie) — not Raspberry Pi OS. Cloned the repo to `/development/pantry`
  there, verified the aarch64 release binary checksum, ran `pantry status` (exit 0; Soar
  not installed, 1978 dpkg packages, 103 upgradable, feeds definitions 2, unmanaged
  `debian`/`raspi`; saved at `docs/pi-status-sample.txt`) and `pantry upgrade --dry-run`
  (exit 0). In a throwaway `/tmp/pantry-soar-test` prefix with `soar` v0.14.2 and the
  pantry aarch64 metadata, `soar install arduino-ide` and `pinta` reported `Package … not
  found` / `No packages to install` and exited 0 (both absent from the aarch64 index); the
  test prefix was removed, the repo clone remains on the Pi. `rasptv-headless`
  (192.168.0.96) was unreachable (no route to host).
- **Commits**: work `fb90495` (feat 08), docs `1ffb753` (Pi sample), then this handoff
  commit (note move + roadmap tick). Output lives in `/development/pantry`: `src/upgrade.rs`,
  `src/main.rs`, `Cargo.toml`/`Cargo.lock`, `docs/upgrade.md`, `docs/upgrade-sample.txt`,
  `docs/pi-status-sample.txt`, `docs/index.md`, `README.md`, `roadmap/ROADMAP.md`.

Usage: 1991484 tokens total; $0.062102
