# 0003 — Zero third-party dependencies (Rust std only)

**Date:** 2026-12-19 · **Status:** current

## Decision

The `pantry` CLI uses the Rust standard library only. `Cargo.toml` keeps `[dependencies]`
empty and `Cargo.lock` contains nothing but the crate itself. The bounded parsers the CLI
needs are hand-written and tested: the `feeds/<id>.toml` subset parser, the OpenPGP v4
fingerprint reader, the deb822 / one-line apt source parsers, and any JSON output added
later (hand-emitted with std string escaping, no serde).

## Why

- **Offline, reproducible build:** `cargo build --offline` / `cargo test --offline` work
  from the committed lockfile alone, with no registry fetch.
- **Supply-chain surface:** pantry writes root-owned files under `/etc/apt`; a zero-crate
  build keeps the dependency tree auditable by reading this repository alone.
- **Sovereignty and size:** no telemetry or network code exists; the release binaries are
  small static musl builds for x86_64 and aarch64.

## Consequences

- The hand-written parsers are deliberately **subsets** and must fail closed on unsupported
  input (an error, never best-effort guessing); each stays covered by tests, and new syntax
  is added only with a test.
- The deferred `--json` machine output uses hand-emitted JSON escaping with std only; the
  output contract is still decided first (decision before implementation).
- Adding any third-party crate is a superseding decision, not a casual change.
