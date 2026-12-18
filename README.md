# pantry

One thin dispatcher over the three install channels of the workstation: **Soar** for
release-assets (static binaries, AppImages, vendor tarballs), **apt** for native packages
(report only), and **pantry feeds** for third-party apt sources + keys. pantry is a
reporter and a thin dispatcher — never a resolver.

The repo is also the **channel**: `packages/` (soar-format definitions for tools soarpkgs
lacks) and `feeds/` (declarative apt source definitions with pinned key fingerprints).
Artifacts are never committed here — upstream releases and GitHub Releases hold them.

## Navigation

| Want to know | Read |
|---|---|
| The design (three channels, repo layout, trust model, scope) | [`docs/plan.md`](./docs/plan.md) |
| Why Soar was adopted (capability + coverage tables) | [`docs/bake-off.md`](./docs/bake-off.md) |
| What is done / next | [`roadmap/ROADMAP.md`](./roadmap/ROADMAP.md) |
| Decisions taken here | [`decisions/INDEX.md`](./decisions/INDEX.md) |
| Docs map | [`docs/index.md`](./docs/index.md) |
| Agent operating contract | [`AGENTS.md`](./AGENTS.md) |

## Install

Grab the static binary for your architecture from the [latest release](https://github.com/delfin-flow/pantry/releases/latest) — `pantry-x86_64-linux` on x86_64 workstations, `pantry-aarch64-linux` on the Pi (arm64) — make it executable and put it on `PATH` (for example `install -m 755 pantry-aarch64-linux ~/.local/bin/pantry`).

## Current state

Bootstrapped 2026-12-18: repo created (public, `delfin-flow/pantry`), BSD-3-Clause, signed
Soar channel and feeds live, and the Rust `pantry` CLI has `status`, `upgrade` and `feeds`
(`v0.2.0`). See the roadmap for the work order.

Sibling tooling that is being replaced: `~/Apps/apps.yml` + `~/Apps/apps-manage` (the
pre-pantry registry/script).

## Licence

BSD 3-Clause — see [`LICENSE`](./LICENSE).
