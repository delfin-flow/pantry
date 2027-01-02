# pantry

One thin reporter and dispatcher over the three install channels of a Linux
workstation: **Soar** for release-assets, **apt** for native packages (report only), and
**pantry feeds** for third-party apt sources + keys. It is never a resolver — no
dependency trees (decisions 0011, 0016). The repo is also the **channel**: `packages/`
(soar-format definitions) and `feeds/` (declarative apt sources with pinned key
fingerprints). Public, BSD-3-Clause.

## Requirements

- Rust `1.100.1` (pinned in `rust-toolchain.toml`), musl targets for release builds.
- Zero third-party crates: `Cargo.toml` has no dependencies, `Cargo.lock` contains only
  `pantry` (decision 0003).
- `curl` and `sha256sum` for `install.sh`.

## Run dev

```sh
just check                  # the gate: cargo fmt --check + clippy + test (offline)
cargo build                 # debug binary at target/debug/pantry
cargo run -- status         # read-only report
cargo test                  # unit + binary contract tests (offline, hermetic)
cargo fmt --all -- --check  # formatting gate
cargo clippy --all-targets -- -D warnings
```

`cargo build --offline` / `cargo test --offline` work from the committed lockfile alone.
Tests run against an isolated fixture (temp HOME/XDG, stub tools on a constrained PATH, a
temp feed registry) with no network and no host state.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/delfin-flow/pantry/main/install.sh | sh
```

The installer detects the architecture, verifies the release asset's sha256, installs
`~/.local/bin/pantry` (`PANTRY_BIN_DIR` overrides), adds guarded PATH blocks to the login
shell's rc file (`~/.profile` for bash/sh, `~/.zshrc` for zsh), serializes runs on a state
lock and logs transitions to `$XDG_STATE_HOME/pantry/install.log`. Pin a release with
`| sh -s -- --version v0.7.2`; remove with `| sh -s -- --uninstall`. Upgrade with
`pantry upgrade`. Decisions 0008, 0009.

## Similar tools

- **Soar** (pkgforge) — release-asset package manager; pantry delegates release-assets to it.
- **topgrade** — multi-updater dispatcher over many package managers and tools.
- **metapac** — declarative apt/package intent (`sync`), the declarative-package sibling.
- **apt / dpkg** — the native package channel pantry reports on and delegates upgrades to.
- **Homebrew** — the cross-platform tap/recipe model the `packages/` channel resembles.

## Current state

Bootstrapped 2026-12-18 and shipped through `v0.7.2` (`delfin-flow/pantry`, crates.io
`pantry`). The CLI is a single zero-dependency Rust binary in the JigsawFlow application
shape (`src/contracts/`, `facades/`, `domain/`, `components/`, `commands/`, wired in
`registry.rs` + `boot.rs`; decision 0017):

- `status` — Soar + apt + feeds report, active-profile pin states, PATH self-check.
- `feeds audit|apply|remove` — scoped `.sources` + keyring, backed up, revertible.
- `upgrade` — delegates to Soar and apt, audits feeds only, self-updates (or points at `cargo install` when cargo-managed).
- `audit` — read-only survey of unmanaged software with migration suggestions, request links, `[audit] ignore` / `paths`, `[pin]` and `[channel]` locks.
- `config test|fresh|open` — hand-edited `~/.config/pantry/config.toml`.
- `profile list|show|test|apply` — shared app/version policies, channel locks and shadow reporting (decisions 0012–0016, 0018, 0022).

The signed Soar channel (`packages/` + metadata release) and the `feeds/` registry (10 third-party apt feeds) are live; CI builds x86_64 and aarch64 static binaries.

## For contributors

Start with [`AGENTS.md`](./AGENTS.md) (agent contract + navigation), [`docs/plan.md`](./docs/plan.md)
(the design authority), [`roadmap/ROADMAP.md`](./roadmap/ROADMAP.md) (what is done/next),
and [`decisions/INDEX.md`](./decisions/INDEX.md) (the decision register). Quality gate:
`cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.

## Licence

BSD 3-Clause — see [`LICENSE`](./LICENSE).
