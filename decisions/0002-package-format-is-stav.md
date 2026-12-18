# 0002 — The package format is the current stav one (corrects `docs/plan.md` §3)

**Date:** 2026-12-18 · **Status:** current

## Decision

The `packages/` tree follows the **current soarpkgs format** (`pkgforge/soarpkgs`
`docs/FORMAT.md`, checked 2026-12-18), not the older `pkg.toml` + `sbuild` shape that
`docs/plan.md` §3 names:

```
maintainers.stav
packages/<name>/package.stav        # identity, update policy, artifacts (stav)
packages/<name>/<version>.pin.stav  # URLs, hashes, measurements — written by tooling
interface/                          # schema for editors / `stav check`
```

Tooling is `soar recipe`: `new`, `resolve` (writes the pin), `check` (offline CI gate),
`verify`, `index --arch x86_64-linux -o index.json` (offline), `interface`. The index is
converted with `soar json2db … -r pantry`, compressed with `zstd`, signed with minisign and
published to GitHub Releases — the same pipeline soarpkgs runs (`release-metadata.yaml`).
`soar recipe …` is in the nightly soar build; the v0.14.2 release binary does not have it.

## Why

The tooling and format moved between the bake-off (2026-11-28) and now. Writing `pkg.toml`
would be a dead format; the live format is typed stav checked against a schema.

## Consequences

- `docs/plan.md` §3's `pkg.toml` lines are superseded by this entry (the design — three
  channels, one repo, signed index — is unchanged).
- Maintainer id for this repo: **`delfinflow`** in `maintainers.stav`.
