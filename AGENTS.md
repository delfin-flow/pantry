# AGENTS.md — pantry

Operating contract for the **pantry** repository. Read this first.

## What this is

**pantry** is a reporter and a thin dispatcher over three install channels — it is never a
resolver. This repo is the **channel**: `packages/` holds soar-format definitions
(`packages/<name>/pkg.toml` + a resolved version file) for tools soarpkgs lacks, `feeds/`
holds apt source definitions (uri, suites, components, archs, key fingerprint + public key),
`keys/` holds the minisign public key that signs the Soar index.

Nothing is built anywhere: upstream ships the artifacts, CI (GitHub Actions) resolves, hashes,
audits and signs metadata. Locally only consumption runs (`soar install`, `pantry feeds apply`,
`apt-get upgrade`).

## Navigation

| Need | Read |
|---|---|
| The design (three channels, repo layout, trust model, scope) | `docs/plan.md` |
| Why Soar (capability + coverage tables) | `docs/bake-off.md` |
| Docs map | `docs/index.md` |
| What is done / next | `roadmap/ROADMAP.md` |
| Decisions taken here | `decisions/INDEX.md` |
| Work queue (handoff notes) | `handoffs/open/` → done moves to `handoffs/done/` |

## Non-negotiables

- **pantry never resolves.** It reports and delegates: release-assets → Soar, apt-native →
  apt (report only, `apt-get upgrade` exec'd), third-party apt sources → pantry feeds.
- **No artifact in git.** Metadata goes to GitHub Releases; artifacts stay upstream.
- **Key rotation is a human-reviewed PR, never auto-merged.** A wrong version bump fails CI;
  a wrong key change installs a backdoored feed.
- **Per-arch is metadata, not a build.** `[host].supported` declares `x86_64-linux` /
  `aarch64-linux`; an app with no arm64 asset is simply absent there.
- **Feeds write only their own files**: `/etc/apt/sources.list.d/pantry-<id>.sources` +
  `/etc/apt/keyrings/pantry-<id>.asc`, scoped via `Signed-By` — never the global keyring.
  `remove` deletes those two files only and never claims to uninstall dpkg packages.
- **Paid/licence-gated apt sources** are gated behind the feeds config / CLI flag, not
  enabled by default. Free official apt repos (e.g. Microsoft Edge, Docker) are the default
  content.
- **Soar install layout is its default** `~/.local/share/soar`. The pantry CLI is a single
  Rust binary; CI builds releases for x86_64 and aarch64.
- **Anything on the real machine that alters files is backed up first** and must be
  revertible; no silent system changes.

## Repo conventions

- Decisions: `decisions/NNNN-<slug>.md` + one line in `decisions/INDEX.md`; revised in place
  via a later decision, never by editing history.
- Handoffs: `handoffs/open/YYYY-MM-DD-NN-<model>-<slug>.md` (see the `handoff` instruction);
  complete → `handoffs/done/` + `## Result`.
- Commits: `feat (NN)`, `fix (NN)`, `chore`, `docs`.
