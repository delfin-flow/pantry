# AGENTS.md — pantry

Operating contract for the **pantry** repository. Read this first.

## What this is

**pantry** is a reporter and a thin dispatcher over three install channels — it is never a
resolver. This repo is the **channel**: `packages/` holds soar-format definitions
(`packages/<name>/package.stav` + a resolved `<version>.pin.stav` file; decision 0002)
for tools soarpkgs lacks, `feeds/` holds apt source definitions (uri, suites, components,
archs, key fingerprint + public key), `keys/` holds the minisign public key that signs
the Soar index.

**Installation never builds** (decision 0007): end users download a pinned artifact and use
it. Packaging/builds happen outside the install — ad-hoc in Docker or in GitHub Actions
(including aarch64); self-built artifacts are release assets of their own packaging repo
and are pinned by hash like upstream artifacts. Metadata goes to GitHub Releases; artifacts
stay upstream; CI resolves, hashes, audits and signs metadata.

## Navigation

| Need | Read |
|---|---|
| The design / proposal (authoritative, one authority per layer) | `docs/plan.md` |
| Why Soar (capability + coverage tables) | `docs/bake-off.md` |
| Docs map | `docs/index.md` |
| What is done / next | `roadmap/ROADMAP.md` |
| Decisions taken here | `decisions/INDEX.md` |
| Work queue (handoff notes) | `handoffs/open/` → done moves to `handoffs/done/` |
| Source layout | `src/contracts/`, `facades/`, `domain/`, `components/`, `commands/`, wired in `registry.rs` + `boot.rs` (decision 0017) |

## Non-negotiables

- **pantry never resolves.** It reports and delegates: release-assets → Soar, apt-native →
  apt (report only, `apt-get upgrade` exec'd), third-party apt sources → pantry feeds.
- **No dependency-tree resolution — never** (decisions 0011, 0016): pantry does not resolve
  dependencies: no dependency graph, no transitive resolution, no dependency lockfile, no
  `depends` handling. Apps, tools **and individual library packages** may each be pinned,
  channel-locked and shadowed; the owning channel (Soar/apt) installs a package whole.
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
- **Zero third-party crates** (decision 0003): the registry, parsers and facades are std-only.

## Validation

```sh
just check                      # fmt + lint + panic-free + test; cargo commands are the contract
cargo fmt --all -- --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline            # 100 unit + 27 CLI contract tests, hermetic/offline
```

`tests/cli.rs` builds an isolated fixture (temp HOME/XDG, stub `soar`/`apt`/`dpkg-query`/
`apt-cache`/`curl` on a constrained PATH, temp feed registry). Never add a test that reads
the host's `/etc/apt`, `~/.config/pantry`, real tools or the network.

## Repo conventions

- Decisions: `decisions/NNNN-<slug>.md` + one line in `decisions/INDEX.md`; revised in place
  via a later decision, never by editing history.
- Handoffs: `handoffs/open/YYYY-MM-DD-NN-<model>-<slug>.md` (see the `handoff` instruction);
  complete → `handoffs/done/` + `## Result`.
- Commits (decisions 0004, 0020): story deliveries `feat (NN)` / `fix (NN)` with the roadmap
  story number; non-story changes `fix:`, `feat:`, `style:`, `chore:`, `docs:`; handoff
  completion `handoff: <slug> done`.
