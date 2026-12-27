# 0014 — audit checks pinned versions; host config outranks profiles and overlaps are reported

- **Date:** 2026-12-27
- **Status:** current

## Decision

`pantry audit` gains a **`Pinned versions (N)`** section: the effective pins (active
profiles + host config) are evaluated exactly like `profile apply` — installed state via
`soar info`/`dpkg-query`, availability via `soar query`/`apt-cache policy`, shadowed copies —
and printed with the migration command or the unavailable reason. A user can see from one
report whether the pinned versions are the ones installed.

The **host config `[pin]` stays the highest layer** (local testing before a profile is
published). When it replaces a profile pin with a *different* version, pantry reports the
overlap: `note: host config overrides profile '<id>' pin <pkg> <profile-version> → <host-version>`
in `pantry status`, `pantry audit`, `pantry profile show` and `pantry profile apply`. A host
pin equal to the profile pin is not an overlap. Pins name end apps/tools only (decision
0011 — no libraries, no dependency trees).

## Why

Profiles promise "the right versions are in use"; without the drift check the promise is
only visible during `profile apply`. The host config is where an operator tries a version
locally before publishing it in a profile — it must win, but the deviation from the profile
must be visible.

## Consequences

- Pin merging is a pure `merge_pins()` (unit-tested) returning `(pins, overrides)`;
  `Policy.overrides` carries the host-over-profile conflicts; `override_lines()` renders
  them.
- `audit` remains read-only and offline: it only shells out to local `soar`, `dpkg-query`
  and `apt-cache`, which it already did for suggestions.
- Exit codes unchanged (reports).
