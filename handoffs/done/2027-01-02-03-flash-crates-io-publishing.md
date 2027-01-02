# Publish pantry to crates.io (`cargo install pantry`) as a fourth install channel

Status: done
Date: 2027-01-02
Model: flash
Agent/Skill: developer
Project: /development/pantry
Source session: flash (pantry, 2027-01-02)

## Task

Add a crates.io publishing path for the `pantry` binary so a Rust user can install it with
`cargo install pantry`: complete the `Cargo.toml` crate metadata, add a `cargo publish` job to
the release workflow (version-gated, needs `CARGO_REGISTRY_TOKEN`, same pattern as
`../innervate`), record the decision, and document it as the developer install channel —
**without weakening decision 0003 (zero third-party dependencies) and with the
`pantry upgrade` self-replace hazard addressed**.

## Why this model

Packaging/metadata + workflow + docs, small code touch if the self-upgrade hazard is fixed —
flash.

## Context gathered

- **Crate facts:** `Cargo.toml` — name `pantry`, version `0.7.2`, edition 2021, BSD-3-Clause,
  repository `https://github.com/delfin-flow/pantry`, **empty `[dependencies]`** (decision
  0003), single `[[bin]] pantry` from `src/main.rs`. `Cargo.lock` contains only the crate.
  `rust-toolchain.toml` pins 1.100.1 with musl targets. So the crate builds with std only and
  `cargo install` is cheap; no `src/lib.rs` (binary-only crate — fine for publishing).
- **Name availability is unverified.** Check `https://crates.io/api/v1/crates/pantry` before
  anything else. If taken: stop and escalate to the owner with options (different crate name
  like `pantry-cli` + `[[bin]] pantry`; or skip crates.io). Do not silently pick another name —
  the binary name is fixed by `install.sh`/`selfupdate.rs`.
- **Metadata likely needed for a clean publish:** `readme = "README.md"`, `keywords`,
  `categories`, optional `rust-version`. **`feeds/*.toml` are load-bearing for the published
  crate**: `src/feeds.rs` embeds all ten committed definitions via
  `include_str!("../feeds/<id>.toml")`, so they must be inside the package (they are — Cargo
  includes the repo files outside `target/`/ignored paths — but verify with `cargo publish
  --locked --dry-run` and inspect the file list; `keys/`/`packages/` are repo-side only).
  `tests/cli.rs` is excluded automatically, and the `feeds::tests::embedded_feed_list_covers_
  all_committed_definitions` unit test guards the embed/list match.
- **`pantry` name is likely NOT free:** the `pantry` crate name on crates.io is unverified from
  this session (`cargo publish --offline --dry-run` cannot reach the network). First action is
  the availability check; budget the possibility of escalation here — this is the main risk to
  the whole task.
- **Innervate publish pattern** (`../innervate/.github/workflows/ci.yml`): separate `publish`
  job, `needs: [gate, prepare-release]`, `if: needs.prepare-release.outputs.publish == 'true'`,
  version check via `curl -fsS "https://crates.io/api/v1/crates/<name>/<version>"`, publish step
  guarded on the `CARGO_REGISTRY_TOKEN` secret with a warning-and-exit-0 when absent,
  `cargo publish --locked`. Combine with the version-gated release workflow
  (`handoffs/open/2027-01-02-02-flash-ci-version-gated-release.md`) so one version bump cuts
  the GitHub release and the crate together. Order matters: publish to crates.io only after the
  GitHub release build succeeds, or in parallel — decide; crates.io yanks/immutability means a
  failed binary build after a publish is not retryable under the same version.
- **Hazard — `pantry upgrade` self-replace vs cargo:** `src/selfupdate.rs` replaces the running
  executable (`std::env::current_exe`) with the latest GitHub release asset. Under
  `cargo install pantry` the binary lives in `~/.cargo/bin/pantry` (or `$CARGO_INSTALL_ROOT`);
  a `pantry upgrade` would overwrite the cargo-managed binary with a static musl release asset
  and leave `~/.cargo/.crates.toml` metadata stale. Options to decide/implement:
  1. Detect the cargo install (path under `.cargo/bin` or `CARGO_INSTALL_ROOT`) and print the
     cargo command (`cargo install pantry --locked --force`) instead of self-replacing;
  2. Or document the behaviour and accept it (bad — silent cross-channel overwrite).
  Recommend option 1 with a unit-testable pure predicate on the exe path. This may warrant a
  small decision entry alongside the channel decision.
- **Model conflict to state explicitly:** decision 0007 says "installation never builds" — that
  covers the channel artifacts (Soar/apt/install.sh). `cargo install` **does** build locally;
  it is the developer/Rust-ecosystem channel and must be documented as such (a short decision
  entry superseding nothing but scoping 0007), not folded into install.sh or Soar.
- **Docs to touch:** `README.md` Install section (new `cargo install pantry` line under a
  "from source / Rust" note), `AGENTS.md` navigation/conventions if it lists channels,
  `roadmap/ROADMAP.md` narrative entry, `decisions/INDEX.md` + a new decision
  `decisions/0017-crates-io-channel.md`, `docs/cli.md` only if `upgrade` semantics change.
- **Version bump:** validate the publish flow with the next real bump (e.g. `0.7.3`); a dry run
  `cargo publish --locked --dry-run` can be done now without bumping.

## Handoff to flash

1. Check name availability on crates.io (API or `cargo search pantry`); if taken, stop and
   report to the owner.
2. Inspect `src/feeds.rs`/`src/` for `include_str!`/embedded data and run `cargo publish
   --locked --dry-run` to verify the package file set; add missing `Cargo.toml` metadata.
3. Implement the `upgrade` cargo-install guard (pure predicate + unit test + message) and
   decide the crates.io-vs-release ordering in the workflow.
4. Add the `publish` job to `.github/workflows/release.yaml` (version-gated, token-guarded,
   `--locked`), mirroring innervate; note the `CARGO_REGISTRY_TOKEN` secret must be set by the
   owner.
5. Write `decisions/0017-crates-io-channel.md` (+ INDEX line) covering: channel scope vs 0007,
   name, metadata, token secret, publish ordering, and the `upgrade` guard.
6. Update `README.md`, `roadmap/ROADMAP.md`; verify `cargo test --locked --all-targets`,
   `cargo clippy --all-targets -- -D warnings`, `cargo publish --locked --dry-run`.
7. Note the result here → `handoffs/done/` + `## Result`; commit + push.

## Result

**Blocked on the crate name — escalated to the owner (handoff stop condition).**

- **Name check:** `GET https://crates.io/api/v1/crates/pantry` → HTTP 200: the `pantry` crate name is
  already taken (existing crate `pantry` v1.0.2, repository `rhymu8354/Pantry`, 2020; `cargo search`
  confirms). Per the handoff I did **not** pick another name, did not add the publish job and did not
  write decision 0017 — all of those depend on the owner's choice.
- **Options for the owner** (all verified free on crates.io unless noted, with `[[bin]] name = "pantry"`
  kept so `install.sh` / `selfupdate.rs` are unaffected): `pantry-cli` (404/free), `pantry-tool`
  (404/free), `pantry-bin` (404/free), `pantry-installer` (404/free); note `pantry-rs` is taken (200).
  Or skip crates.io entirely and keep the three existing channels.
- **Name-independent prep landed** (commit `13ff3c4`, `56fa949`):
  - `Cargo.toml` metadata completed: `readme`, `keywords`, `categories`, plus an `include` list that
    trims the package to 28 files (`src/**`, `tests/**`, `feeds/*.toml` — all ten embedded via
    `include_str!` —, `README.md`, `LICENSE`; `packages/`, `keys/`, `handoffs/`, `decisions/`,
    `docs/`, `backups/`, `reviews/` stay repo-side). `cargo publish --locked --dry-run` packages and
    verifies cleanly (28 files, 355.0 KiB, 97.6 KiB compressed).
  - `pantry upgrade` self-replace hazard fixed: `src/selfupdate.rs` has the pure predicate
    `is_cargo_managed(exe, bin_dirs)` (`$CARGO_INSTALL_ROOT/bin`, `$CARGO_HOME/bin`, `~/.cargo/bin`),
    unit tests, and `cargo_install_command()` built from `env!("CARGO_PKG_NAME")` so the hint is
    correct under whichever crate name is chosen. A newer release found from a cargo-managed binary
    now reports `skipped (cargo-managed; run \`cargo install <crate> --locked --force\`)` instead of
    overwriting `~/.cargo/bin/pantry` and desyncing `.crates.toml`. Documented in `docs/cli.md` and
    `docs/upgrade.md`.
- **Remaining once the owner decides the name:** rename the crate in `Cargo.toml`/`Cargo.lock` (binary
  name stays `pantry`), add the version-gated, token-guarded `publish` job to
  `.github/workflows/release.yaml` after `release` (so crates.io publish only runs after the GitHub
  binaries build+release succeed; crates.io immutability means a failed build after publish is not
  retryable under the same version; `CARGO_REGISTRY_TOKEN` secret must be set by the owner), write
  `decisions/0017-crates-io-channel.md` (+ INDEX line: scopes 0007 for the developer-only
  `cargo install` build channel), and add the channel line to `README.md`/
  `roadmap/ROADMAP.md`.
- **Verified locally:** `cargo fmt --all -- --check`, `cargo clippy --offline --all-targets -- -D
  warnings`, `cargo test --locked --all-targets` (78 unit + 18 integration passed),
  `cargo publish --locked --dry-run --allow-dirty --offline` is expected to fail offline; the online
  dry-run packages 28 files and verifies the build.
- **Files:** `/development/pantry/Cargo.toml`, `/development/pantry/src/selfupdate.rs`,
  `/development/pantry/docs/cli.md`, `/development/pantry/docs/upgrade.md`; commits `13ff3c4`,
  `56fa949` plus the handoff note commit.

Usage: 1009470 tokens total; $0.035813
