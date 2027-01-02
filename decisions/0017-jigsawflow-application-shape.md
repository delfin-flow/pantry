# 0017 — JigsawFlow application shape, std-only registry

- **Date:** 2027-01-02
- **Status:** current

## Decision

`pantry` adopts the mandatory JigsawFlow application shape (engineering guideline §0):

- `src/contracts/` — pure traits: the external-dependency contracts (`ProcessRunner`,
  `FileSystem`, `Environment`, `ReleaseChannel`) and the service contracts the CLI surface
  resolves (`StatusService`, `FeedService`, `ProfileService`, `AuditService`,
  `ConfigService`, `SelfUpdateService`, `UpgradeService`).
- `src/facades/` — the only code that touches the outside world: `std::fs`, `std::process`,
  `std::env` and `curl` (through the process facade).
- `src/domain/` — pure models and deterministic logic: the shared bounded TOML parser, the
  fail-closed JSON reader, feed/profile/config models, apt source parsing, decision logic,
  PGP fingerprints, version/checksum helpers. No I/O, no registry.
- `src/components/` — the business logic (status, feeds, profile, audit, config,
  self-update, upgrade) over the contracts, resolved from the registry.
- `src/commands/` — the thin CLI surface: argument parsing, help texts, dispatch.
- `src/registry.rs` — the typed singleton registry; `src/boot.rs` — the single wiring
  point called from `main.rs`.

The registry is hand-rolled over `std` (`TypeId` + `Arc<dyn Any + Send + Sync>`), not the
`singleton-registry` crate: decision 0003 (zero third-party dependencies) stands, and the
guideline is explicit that the *structure* is the rule, not the crate.

## Why

The engineering guideline §0 is a hard owner rule (2026-10-01) that predates this repo's
bootstrap; the 2027-01-02 review (AR-27/AR-28) found the flat eleven-module tree violates
it and that no decision recorded a deviation. Every process, filesystem and environment
access was direct, there was no contract mock seam, and the CLI modules constructed and
executed their own dependencies.

## Consequences

- All delegated processes go through `ProcessRunner` — one place that pins `LC_ALL=C`
  (AR-29) and returns typed outcomes (`Exited`/`NotFound`/`Error`) so a tool failure is
  never conflated with absence (AR-33).
- All filesystem access goes through `FileSystem`; all env/clock/exe access through
  `Environment`; release lookups and downloads through `ReleaseChannel` (injectable, so
  `upgrade --dry-run` and the tests touch no network, AR-39).
- Cross-component calls go through their contract in the registry, never a concrete
  component type.
- Components degrade with a typed error when a contract is absent; no production panic.
