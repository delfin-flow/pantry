# 0015 — per-package channel lock (`[channel]`)

- **Date:** 2027-01-01
- **Status:** current

## Decision

Host config and profiles accept a **`[channel]`** section: `package = "<channel>"`, where the
value is a Soar repository name (e.g. `acme-work`, `pantry`) or `apt`. A locked channel
restricts where that package is taken from:

- locked to a Soar repository: only that repository's items count (the desired version must
  exist there); there is **no fallback** to another Soar repository and no fallback to apt,
  even when the version exists elsewhere; the error names the locked channel and what it has
  (`version X not in locked channel acme-work (has 1.0)` / `not in locked channel acme-work
  (present in soarpkgs)`);
- locked to `apt`: only apt counts (installed == desired → ok; `apt-get install pkg=version`
  printed when available; otherwise unavailable) — Soar channels are ignored;
- without a lock the precedence order (decision 0012) applies as before.

Merge semantics are the same as pins: later active profiles override earlier ones; the host
config overrides profiles (local testing) and every host-vs-profile overlap with a different
channel is reported as `note: host config overrides profile '<id>' channel <pkg> <profile>
→ <host>` in `status`, `audit`, `profile show` and `profile apply`. An equal channel is not
an overlap.

## Why

With several Soar repositories carrying the same package at different versions (a company
private repo on an older pinned build, a public repo with something newer), the version pin
alone cannot say *where* the package comes from — a new version appearing in another repo
must not be able to satisfy or replace the locked source. Version lock + channel lock
together are an exact statement: this package, this version, that channel.

## Consequences

- `Config.channels` / `Profile.channels` / `Policy.channels` (+ `channel_overrides`,
  `merge_channels()`, pure and unit-tested); `decide()` honours the lock before precedence.
- `profile show` lists channel locks; `config test` counts them; the config template
  carries the `[channel]` example.
- Locked-repo availability is still read from `soar query` (local index) — no network.
