# 0019 — `pantry audit` default scan dirs and `[audit] paths`

- **Date:** 2027-01-02
- **Status:** current · amends 0010

## Decision

`pantry audit` scans the standard Debian executable dirs by default —
`~/.local/bin`, `~/.local/sbin`, `~/bin`, `/usr/local/bin`, `/usr/local/sbin` — and accepts
extra scan locations via `[audit] paths = ["~/…"]` (home-expanded) in the host config,
appended to the defaults. Each extra path is scanned for unmanaged executables and
AppImages with the same rules as the defaults.

The scanner reads its directories through the filesystem facade; the config key is part of
the `[audit]` contract validated by `pantry config test`.

## Why

Decision 0010 defined `[audit] ignore` and `[pin]` only; v0.7.2 added `[audit] paths` and
the wider default dirs without a decision record (review AR-46, engineering invariant 9).
This records the contract after the fact so the decision set matches the shipped CLI.

## Consequences

- `config.rs` template, `docs/cli.md` and the audit help document both the default dirs and
  `[audit] paths`.
- `desktop entries` and `/opt` scanning are unchanged.
