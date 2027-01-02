# Gate the CLI release workflow on a Cargo.toml version bump (innervate pattern)

Status: done
Date: 2027-01-02
Model: flash
Agent/Skill: developer
Project: /development/pantry
Source session: flash (pantry, 2027-01-02)

## Task

Change `.github/workflows/release.yaml` so releasing is **idempotent and version-gated** like
`../innervate/.github/workflows/ci.yml`: a push to `main` reads the version from `Cargo.toml`;
if release `v<version>` already exists on GitHub the release jobs are skipped; if it does not,
the two musl binaries are built and the GitHub release `v<version>` is created automatically —
no manual tag push needed. `test` stays on every push and pull request. Also add the missing
quality gate (`cargo fmt --all -- --check` and `cargo clippy --all-targets -- -D warnings`) to
the `test` job.

## Why this model

Mechanical workflow YAML + small YAML syntax check — flash.

## Context gathered

- **Current `release.yaml`:**
  - `on: push` (all branches), `pull_request`, `workflow_dispatch`.
  - `test` job: checkout, Rust 1.100.1, `cargo test --locked --all-targets`, `cargo build
    --locked --release`. Runs on everything.
  - `build` job: `if: startsWith(github.ref, 'refs/tags/v')`, needs `test`, matrix
    `x86_64-unknown-linux-musl` (ubuntu-24.04) and `aarch64-unknown-linux-musl` (ubuntu-24.04-arm);
    installs `musl-tools`; builds static binary; packages asset `pantry-<arch>-linux` +
    `.sha256`; uploads artifact.
  - `release` job: `if: startsWith(github.ref, 'refs/tags/v')`, needs `build`, `contents: write`,
    publishes the artifacts to GitHub Release named by `GITHUB_REF_NAME`.
  - **So today a release only happens when someone manually pushes a `vX.Y.Z` tag.** The
    version in `Cargo.toml` is not consulted.
- **Innervate pattern to copy** (`../innervate/.github/workflows/ci.yml`):
  - `prepare-release` job runs only on `push` to `main` (or `workflow_dispatch`); reads
    `version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n1)` into a job output
    and checks whether release `v<version>` already exists (`gh release view "v${version}"`),
    outputting `release=true|false`.
  - Downstream jobs `if: needs.prepare-release.outputs.release == 'true'`; a push that does not
    change the version skips them.
  - Release creation uses `gh release create "v${version}" ...` explicitly (not the pushed tag).
- **Constraints specific to pantry:**
  - Asset names are load-bearing: `install.sh` and `src/selfupdate.rs` expect
    `pantry-x86_64-linux` / `pantry-aarch64-linux` plus the `.sha256` files on release
    `v<version>`. `pantry upgrade` resolves the tag from the `releases/latest` redirect; keep
    the release a normal published release (not draft/prerelease).
  - `metadata.yaml` (the `metadata` release, tagged `metadata`) is a separate workflow — do not
    touch it. Verify a `v<version>` release still wins `releases/latest` (it does today; creating
    a new `v<version>` release makes it newer than `metadata`).
  - Tag push support: keep or drop the `refs/tags/v` path? Simplest: `release.yaml` releases from
    `main` via `prepare-release`; a manual tag push may still be kept as a fallback, but avoid
    double-releasing (use the same existence check).
  - `workflow_dispatch` should still work (force re-check / re-upload path).
  - `cargo fmt --all -- --check` currently **fails** on `src/audit.rs`; run `cargo fmt --all`
    and include the formatting fix in the same commit or a prior `style:` commit so the new
    gate is green. Clippy is already clean locally (`cargo clippy --offline --all-targets --
    -D warnings`).
  - Rust toolchain pin: keep 1.100.1 and the pinned action SHAs already in the file.
- **No crate version bump needed for this change** — but note: if the version stays `0.7.2`,
  release `v0.7.2` may already exist; confirm with `gh release view v0.7.2` before relying on
  auto-release in the same push. Behaviour change only affects future bumps.

## Handoff to flash

1. Read `.github/workflows/release.yaml` and `../innervate/.github/workflows/ci.yml`
   (`prepare-release`, `build-release`, `release` jobs).
2. Add `prepare-release` (version read + `gh release view` check) and gate `build`/`release` on
   its output; switch `release` to create `v<version>` explicitly; keep asset names unchanged.
3. Add `cargo fmt --all -- --check` and `cargo clippy --all-targets -- -D warnings` to `test`;
   run `cargo fmt --all` to fix the existing drift.
4. Verify locally: `cargo fmt --all -- --check`, `cargo clippy --offline --all-targets -- -D
   warnings`, `cargo test --locked --all-targets`; validate YAML (e.g. `python3 -c 'import
   yaml,sys; yaml.safe_load(open(".github/workflows/release.yaml"))'` if PyYAML present, or
   `actionlint` if available); confirm the version extraction sed returns `0.7.2`.
5. Update `README.md`/`docs/` if any wording describes releasing as tag-push driven; note the
   result here → `handoffs/done/` + `## Result`; commit (`chore:` or `fix:`) + push.

## Result

`.github/workflows/release.yaml` now releases idempotently and version-gated (innervate
pattern):

- `prepare-release` runs on push to `main`, `v*` tag push, or `workflow_dispatch`; reads
  `version` from `Cargo.toml` (tag pushes must match `v<version>`), checks
  `gh release view v<version>` and outputs `release=true|false` (with `workflow_dispatch`
  input `force: true` to re-upload onto an existing release).
- `build` and `release` are gated on `needs.prepare-release.outputs.release == 'true'`; the
  release job creates `v<version>` explicitly (or uploads `--clobber` when it exists) with
  asset names unchanged (`pantry-x86_64-linux` / `pantry-aarch64-linux` + `.sha256`).
- `test` still runs on every push and pull request, now with
  `cargo fmt --all -- --check` and `cargo clippy --all-targets -- -D warnings` (rustfmt +
  clippy components added to the pinned 1.100.1 toolchain).
- Formatting drift fixed across `src/` and `tests/` (`cargo fmt --all`); remaining pinned
  action SHAs and the separate `metadata.yaml` workflow untouched.

Verified locally: `cargo fmt --all -- --check`, `cargo clippy --offline --all-targets -- -D
warnings`, `cargo test --locked --all-targets` (18 passed), YAML parsed with PyYAML, version
extraction returns `0.7.2`; existing release `v0.7.2` confirmed via `gh release view` (so the
next main push skips build/release and only runs `test`).

Files: `/development/pantry/.github/workflows/release.yaml`, formatted sources under
`/development/pantry/src` and `/development/pantry/tests`. Commits: `05bfada`, `2cc7534`,
`430c579` (pushed to `main`).

Usage: 340909 tokens total; $0.015325
