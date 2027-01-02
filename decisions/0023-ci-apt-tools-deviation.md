# 0023 — CI build-tool apt packages stay unpinned (recorded deviation)

- **Date:** 2027-01-02
- **Status:** current · records a deviation from the AR-21 pinning goal

## Decision

GitHub Actions workflows install the runner image's `apt` packages (`musl-tools`,
`zstd`, `jq`, `minisign`) without a version pin. Everything that is a trust anchor
remains pinned: all actions by commit SHA, the Rust toolchain (`1.100.1`), the pinned
soar source archive by SHA-256, the release binaries by `sha256sum`, and the published
metadata by minisign (verified against the committed key).

## Why

Pinning Ubuntu archive package versions breaks the job whenever the runner image's
`apt-get update` moves to a newer candidate (and the runner image itself is already
unpinned OS state). These tools are build-time conveniences, not inputs to the published
trust chain: the trust anchor is the signed output (minisign over the index, sha256 over
the CLI binaries) and the committed key, not the version of `jq` or `zstd` on the
runner. The alternative — vendoring verified static binaries for each tool — adds more
supply-chain surface than it removes.

## Consequences

- `release.yaml` / `metadata.yaml` keep `apt-get install -y <tool>` with a comment
  pointing here.
- If a CI tool ever becomes part of the trust chain (e.g. it computes a published hash
  that is not independently verified), it must be pinned by version or by verified
  binary — this deviation does not cover that case.
