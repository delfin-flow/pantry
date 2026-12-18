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

## Current state

Bootstrapped 2026-12-18: repo created (public, `delfin-flow/pantry`), BSD-3-Clause, project
artifacts in place. **Nothing built yet** — see the roadmap for the work order.

Sibling tooling that is being replaced: `~/Apps/apps.yml` + `~/Apps/apps-manage` (the
pre-pantry registry/script).

## Licence

BSD 3-Clause — see [`LICENSE`](./LICENSE).
