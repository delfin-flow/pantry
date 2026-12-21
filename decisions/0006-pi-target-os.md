# 0006 — Pi/aarch64 validation target is Debian GNU/Linux 13 trixie

- **Date:** 2026-12-21
- **Status:** current

## Decision

The aarch64 validation target for pantry is **Debian GNU/Linux 13 (trixie) on the Pi
`rasptv`** (Raspberry Pi 4 Model B). This supersedes decision 0001's stale line
"Target on the Pi is Raspberry Pi OS arm64, headless via SSH"; the headless-via-SSH part
still holds.

## Why

The 2026-12-18 story-08 validation pulled the repo and ran the aarch64 binary on `rasptv`
and established Debian 13 trixie arm64, not Raspberry Pi OS (`docs/index.md`, 2026-12-18
Pi validation; `docs/pi-status-sample.txt`). Decisions are revised in place only via a later
decision, so the correction is recorded here rather than editing 0001.

## Consequences

- Decision 0001's "Raspberry Pi OS arm64" line is superseded by this entry; the rest of
  0001 stands.
- CI release builds and validation notes refer to Debian 13 trixie arm64 (`rasptv`).
