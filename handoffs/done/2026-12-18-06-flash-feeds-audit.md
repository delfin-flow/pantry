# Feeds — `feeds/*.toml` definitions + `pantry feeds audit` (read-only)

Status: done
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

## Result

Done. Declarative feed registry and read-only `pantry feeds audit` implemented (zero
dependencies, no root/network/writes, exit 0 always):

- `feeds/microsoft-edge.toml` — free; `https://packages.microsoft.com/repos/edge`, suite
  `stable`, component `main`, arch `amd64` (vendor arm64/armhf indexes are empty, checked
  2026-12-18); verified fingerprint `BC528686B50D79E339D3721CEB3E94ADBE1229CF` with the
  public key committed inline.
- `feeds/docker.toml` — free; `https://download.docker.com/linux/debian`, suite `trixie`,
  component `stable`, archs `amd64, arm64`; verified fingerprint
  `9DC858229FC7DD38854AE2D88D81803C0EBFCD88`; key byte-identical to the live
  `/etc/apt/keyrings/docker.asc`. Vendor keys were fetched once into `/tmp` and checked with
  `gpg --show-keys --with-fingerprint`.
- `pantry feeds audit` (`src/feeds.rs`, `src/pgp.rs`): parses feed definitions (custom
  TOML-subset parser), deb822 `.sources` + one-line `.list` sources, computes OpenPGP v4
  fingerprints in-process (no `gpg` needed), and reports each declared feed as
  `id — declared / present|not present / key-matches|key-mismatch|key-absent / enabled|disabled`
  (with `paid = true` shown as gated), then lists present sources with no definition as
  `unmanaged`. `pantry status` now reports the definition count. Definitions load from
  `PANTRY_FEEDS_DIR`, a discovered `feeds/` directory, or the copy embedded in the binary.
- Tests: 20 unit tests (TOML feed fixtures, deb822/list fixtures, fingerprint/SHA-1 vectors,
  committed keys, match/mismatch/absent/unmanaged report); `cargo test --locked` passes;
  release build (`cargo build --locked --release`) succeeds.
- Real-machine audit (read-only): Docker `declared / present / key-matches / enabled`;
  Microsoft Edge `declared / not present / key-absent / disabled`; 11 unmanaged sources.
  Sample output saved at `docs/feeds-audit-sample.txt`; schema/notes at `docs/feeds.md`.
- Work commit `c0d9562`; output lives in `/development/pantry` (`feeds/`, `src/feeds.rs`,
  `src/pgp.rs`, `src/main.rs`, `src/status.rs`, `docs/feeds.md`,
  `docs/feeds-audit-sample.txt`, `docs/index.md`).

Usage: 2657578 tokens total; $0.094623
