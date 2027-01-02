# pantry

One thin dispatcher over the three install channels of the workstation: **Soar** for
release-assets (static binaries, AppImages, vendor tarballs), **apt** for native packages
(report only), and **pantry feeds** for third-party apt sources + keys. pantry is a
reporter and a thin dispatcher — never a resolver. **It never resolves dependency trees**
(decisions 0011, 0016): apps, tools and individual library packages can each be pinned,
channel-locked and shadowed; dependency resolution stays with Soar/apt.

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

```sh
curl -fsSL https://raw.githubusercontent.com/delfin-flow/pantry/main/install.sh | sh
```

Detects the architecture (x86_64 / aarch64), downloads the release asset and its `.sha256`,
verifies the checksum, installs `~/.local/bin/pantry` (`PANTRY_BIN_DIR` overrides) and adds
the guarded PATH blocks (`~/.local/bin` and `~/.local/share/soar/bin`) to the shell's rc
file (`~/.profile` for bash/sh, `~/.zshrc` for zsh; `PANTRY_PROFILE_FILE` overrides). It
also checks for `soar` — the dependency pantry delegates release-asset packages to — and
prints its install command when missing (`--with-soar` installs it). Pin a release with
`| sh -s -- --version v0.4.1`; remove with `| sh -s -- --uninstall` (deletes the binary and
pantry's own PATH block from every rc file it may have been written to; Soar's packages and
block stay). Upgrade by running `pantry upgrade`
— it checks the latest release and replaces itself alongside the Soar/apt delegation. The
installer ends with `pantry audit` (what is not managed yet).
Decisions [`0008`](./decisions/0008-lifecycle-install-upgrade-uninstall.md) and
[`0009`](./decisions/0009-installer-owns-path-blocks.md).

## Current state

Bootstrapped 2026-12-18 and shipped through `v0.3.6`: the repo is public
(`delfin-flow/pantry`), BSD-3-Clause, with the signed Soar channel (`packages/` +
metadata release) and the `feeds/` registry (10 declared third-party apt feeds) live.
The `pantry` CLI is a single zero-dependency Rust binary: `status` (Soar + apt + feeds
report), `feeds audit|apply|remove` (scoped `.sources` + keyring, backed up and
revertible), `upgrade` (delegates to Soar and apt, updates pantry itself, audits feeds
only) and `audit` (read-only survey of software not managed by any channel, with migration
commands, request links and `~/.config/pantry/config.toml` ignore/pin/channel entries), `config`
(`test` / `fresh` / `open` the hand-edited config) and `profile`
(`list`/`show`/`test`/`apply` shared app-version policies — company profiles, signed by
the channel that ships them). All nine
bootstrap stories are done; see the roadmap
for the work order and the architecture review (`docs/architecture-review.md`) for open
follow-ups.

Sibling tooling that is being replaced: `~/Apps/apps.yml` + `~/Apps/apps-manage` (the
pre-pantry registry/script).

## Licence

BSD 3-Clause — see [`LICENSE`](./LICENSE).
