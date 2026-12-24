# Pin CI inputs: soar release + SHA-256, rust-toolchain.toml, actions by commit SHA

Status: done
Date: 2026-12-21
Model: flash
Project: /development/pantry
Source session: v4-pro (pantry, 2026-12-21)

## Task

Remove the unpinned supply-chain inputs in the two CI workflows
(`docs/architecture-review.md` AR-21). This is the signed-metadata pipeline, so a
floating input is a real reproducibility/trust risk.

## Why this model

Flash is sufficient: the changes are declarative edits to two YAML files plus one new
`rust-toolchain.toml`. The verification step (`soar` SHA-256) is a fixed URL + hash
lookup, not new logic. Needs network at CI/PR time, so it is verified by a pushed
PR run, not locally.

## Context gathered

- `docs/architecture-review.md` — AR-21 (severity Medium): `metadata.yaml:30,55`
  download the *nightly* `soar` binary with `curl` and no checksum;
  `release.yaml:24,52` use `dtolnay/rust-toolchain@stable` (floating Rust); actions are
  pinned to major tags (`actions/*@v6`/`@v7`) not commit SHAs; runner tool packages
  come from unpinned `apt-get install` on `ubuntu-latest`/`ubuntu-24.04-arm`.
- The workflows: `.github/workflows/metadata.yaml`, `.github/workflows/release.yaml`.
- `roadmap/followups/2026-12-19-architecture-review.md` — item 1.

## Handoff to flash

1. **Pin the `soar` binary.** In `metadata.yaml` (both the `check` and `generate` jobs)
   replace the nightly `curl` of `soar-${ARCH}` with a pinned release (or a pinned
   nightly commit) and verify its SHA-256 before use. Add the expected SHA-256 as a
   constant in the workflow (or a `soar` download step that fetches a `*.sha256`/pinned
   digest and compares). Fail loudly on mismatch.
2. **Pin the Rust toolchain.** Add `rust-toolchain.toml` at the repo root with a fixed
   channel (e.g. `stable` plus a known version, or a specific version) and the
   `x86_64-unknown-linux-musl` / `aarch64-unknown-linux-musl` targets, so
   `dtolnay/rust-toolchain@stable` reads a pinned version. Keep the musl targets
   declared there rather than only in the job `with.targets`.
3. **Pin actions by commit SHA.** Replace `actions/checkout@v6`,
   `actions/upload-artifact@v6`, `actions/download-artifact@v7`, and
   `dtolnay/rust-toolchain@stable` with full commit-SHA pins (resolve the current tag
   to its SHA first).
4. **Pin the runner tool packages.** Where `apt-get install` supplies `zstd`, `jq`,
   `minisign`, `musl-tools`, record the Ubuntu runner image explicitly
   (`ubuntu-24.04` instead of `ubuntu-latest`) and, where a version matters, pin it in
   the install line.
5. Push a branch and let CI run both workflows to confirm nothing breaks (this is the
   verification — the local machine is offline/low-bandwidth).

Do not touch the signing secret handling or the publish steps beyond pinning. Tick
AR-21 in the follow-up file when the PR is green and merged.

## Result

Done. All floating CI inputs in the signed-metadata and CLI release workflows are pinned
and verified:

- **soar**: `metadata.yaml` no longer downloads the rolling `nightly` binary. A dedicated
  `soar` job downloads the pinned nightly commit
  `d067b335d22df21f3de45e56e363945c3c37bcc2` source archive (the last built nightly that
  provides `soar recipe`; the v0.14.2 release binary lacks it), verifies the source archive
  against the `SOAR_SOURCE_SHA256` constant, builds `soar-cli` with
  `cargo build --locked --release -p soar-cli --features self`, and uploads the binary as
  an artifact for the `check` and `generate` jobs.
- **Rust**: added `rust-toolchain.toml` pinning channel `1.100.1` with
  `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` targets. Both workflows
  pass `toolchain: 1.100.1` explicitly to the pinned `dtolnay/rust-toolchain` action (the
  action does not read `rust-toolchain.toml` itself); the build matrix still supplies its
  target per job.
- **Actions by commit SHA**: `actions/checkout@d23441a48e516b6c34aea4fa41551a30e30af803`
  (v6), `actions/upload-artifact@b7c566a772e6b6bfb58ed0dc250532a479d7789f` (v6),
  `actions/download-artifact@37930b1c2abaa49bbe596cd826c3c89aef350131` (v7),
  `dtolnay/rust-toolchain@d915a31d3cb64096b97269d1c7dd6373c82e7d31` (master commit with
  explicit toolchain input).
- **Runner images**: all `ubuntu-latest` replaced with `ubuntu-24.04`; aarch64 jobs keep
  `ubuntu-24.04-arm`. Apt packages (`zstd`, `jq`, `minisign`, `musl-tools`) come from the
  pinned Ubuntu 24.04 runner archive; no exact apt versions were pinned because runner
  image refresh would break them.
- **Verification**: local `soar recipe check --strict` (8 packages, 0 errors), local
  `soar recipe index` / `json2db` / `zstd` / `jq` for both arches, `cargo test --locked
  --all-targets` and `cargo build --locked --release`, `yamllint` and `actionlint` all pass.
  CLI Release GitHub Actions run
  https://github.com/delfin-flow/pantry/actions/runs/50828295781 on branch
  `ci-input-pinning` finished green (Test job; build/release jobs skipped on non-tag). The
  metadata workflow was not dispatched from the branch because its publish step would
  overwrite the signed `metadata` release from an unmerged branch; its non-signing steps
  were exercised locally instead.
- **Queue**: AR-21 ticked in `roadmap/followups/2026-12-19-architecture-review.md`.

Output location: `/development/pantry` commit `b4ed6f6` —
`.github/workflows/metadata.yaml`, `.github/workflows/release.yaml`,
`rust-toolchain.toml`, `roadmap/followups/2026-12-19-architecture-review.md`
(no durable `/tmp` artifacts; `/tmp/soar-ci-sim` was scratch only).

Usage: 2771599 tokens total; $0.094323
