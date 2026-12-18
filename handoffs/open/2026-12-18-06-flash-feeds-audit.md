# Feeds — `feeds/*.toml` definitions + `pantry feeds audit` (read-only)

Status: open
Date: 2026-12-18
Model: flash
Agent/Skill: developer
Project: /development/pantry
Source session: flash (pantry bootstrap, 2026-12-18)

## Task

Define the feed registry (`feeds/<id>.toml`) and implement **`pantry feeds audit`**:
read-only, no root, zero risk — it reports which third-party apt sources are declared,
which are present on the machine, and whether their key fingerprints match.

## Why this model

Design is already fixed in `docs/plan.md` §5; the audit is a read-only parser — flash.

## Context gathered

- Repo `/development/pantry`; `pantry` CLI skeleton from note 03 (Rust single binary).
- Design: `docs/plan.md` §5 — `feeds/<id>.toml` declares `uri`, `suites`, `components`,
  `archs`, the **key fingerprint** (trust anchor) + public key material committed. `apply`
  writes `/etc/apt/sources.list.d/pantry-<id>.sources` (deb822) +
  `/etc/apt/keyrings/pantry-<id>.asc`, scoped with `Signed-By`; `remove` deletes only those
  two files and never claims to uninstall dpkg packages; dual-key rotation window (old +
  new fingerprints listed; fails closed if the vendor rotates first).
- **Feeds policy** (`decisions/0001`): free official apt repositories are the default
  content — the naming examples are **Microsoft Edge**
  (`packages.microsoft.com/repos/edge`, stable) and **Docker** (`download.docker.com/linux/debian`,
  already installed on this machine — audit must report it without changing anything).
  **Paid / licence-gated sources are gated**: add a `paid = true` (or equivalent) field in
  the feed definition and never enable them by default; the CLI requires an explicit flag
  for them in the write path (note 07).
- Read-only inputs for audit: `/etc/apt/sources.list.d/*.sources` (deb822),
  `/etc/apt/keyrings/*`, `/usr/share/keyrings/*`, `apt-cache policy`? Keep to reading files;
  no network, no root.
- Machine facts: MX Linux 25.3 (Debian 13 base). Existing third-party repos on this
  machine (check `/etc/apt/sources.list.d/`) — audit should show them as *unmanaged* unless
  a `feeds/<id>.toml` covers them.

## Handoff to flash

1. Define `feeds/microsoft-edge.toml` (free) and `feeds/docker.toml` (free) with the real
   uri/suites/components/archs and the vendor key fingerprint **verified** from the key
   file (fetch the key once in a scratch dir, compute its fingerprint, record public key
   material). Verify from the live apt files on the machine where possible.
2. Implement `pantry feeds audit` in the Rust CLI: for each declared feed print
   `id — declared / present / key-matches|key-mismatch|absent / enabled`; then list
   present sources with no definition as `unmanaged`. Exit 0 always; no writes, no sudo.
3. Unit-test the parser with fixture strings; `cargo test`; commit + push; build a release.
4. Run `pantry feeds audit` on this machine (read-only) and save the output as a note in
   `docs/` if useful.
5. Tick roadmap story 06; `git mv` this note to `handoffs/done/` with `## Result`.

**Do not**: write to `/etc`, run `apt update`, add keys — that is note 07.

## Commit rule

The result is committed **in this repo, one commit per handoff**: the work commit(s) first
(code/docs/packages), then the note move to `handoffs/done/` (with its `## Result`) plus the
roadmap tick as a separate commit — `git commit -m "handoff: 2026-12-18-06-flash-feeds-audit done"`. Never squash the
two together and never leave the result uncommitted. Push to `origin main`.
