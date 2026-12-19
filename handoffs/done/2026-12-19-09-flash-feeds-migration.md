# Feeds batch 2 — declare the free third-party apt sources and migrate them to pantry

Status: done
Date: 2026-12-19
Model: flash
Agent/Skill: developer
Project: /development/pantry
Source session: flash (pantry feeds, 2026-12-19)

## Task

Add `feeds/<id>.toml` definitions for the free third-party apt sources already configured
on the workstation, make audit recognise them, and prepare the migration of each from the
vendor's own source file to a pantry-managed one. **No sudo in this run** — the operator
runs the printed migration commands.

## Why this model

Each definition is copied/verified from the live `/etc/apt` files + key files; the code
change is adding files to the embedded list + tests — flash.

## Context gathered

- Repo `/development/pantry` v0.2.3. Feed schema & commands: `docs/feeds.md`;
  `FeedDef` in `src/feeds.rs` (fields `id,name,uri,suites,components,archs,paid,packages,
  fingerprints,key`); the embedded copy list is `load_embedded()` in `src/feeds.rs` — every
  new `feeds/<id>.toml` must be added there too.
- Current unmanaged sources on the machine (2026-12-19) and the packages installed from
  them — **all free** (`paid = false`):

  | id | source file | uri / suites / components / archs | key file | installed package(s) |
  |---|---|---|---|---|
  | google-chrome | `google-chrome.sources` | `https://dl.google.com/linux/chrome-stable/deb/` · stable · main | (check `Signed-By` in the file) | `google-chrome-stable` |
  | sublime-text | `sublime-text.sources` | `https://download.sublimetext.com/` · `apt/stable/` | `/etc/apt/keyrings/sublimehq-pub.asc` | `sublime-text` |
  | vscode | `vscode.list` | `https://packages.microsoft.com/repos/code` · stable · main | `/usr/share/keyrings/microsoft.gpg` | `code` |
  | dbeaver | `dbeaver.list` | `https://dbeaver.io/debs/dbeaver-ce` · `/` | `/usr/share/keyrings/dbeaver.gpg.key` | `dbeaver-ce` |
  | claude-desktop | `claude-desktop.list` | `https://downloads.claude.ai/claude-desktop/apt/stable` · stable · main | `/usr/share/keyrings/claude-desktop-archive-keyring.asc` | `claude-desktop` |
  | cloudflared | `cloudflared.list` | `https://pkg.cloudflare.com/cloudflared` · any · main | `/usr/share/keyrings/cloudflare-main.gpg` | `cloudflared` |
  | charm | `charm.list` | `https://repo.charm.sh/apt/` · `*` · `*` | `/etc/apt/keyrings/charm.gpg` | `glow` |
  | codelite | `codelite.list` | `https://repos.codelite.org/debian/` · trixie · devel | (check the file) | `codelite` |

  Read the real contents from `/etc/apt/sources.list.d/*` and the real keys from the key
  files (do not trust the table's summary where the file disagrees).
- **docker**: already declared in `feeds/docker.toml`; the machine still has the vendor's
  `/etc/apt/sources.list.d/docker.sources` + `/etc/apt/keyrings/docker.asc`. Migration
  only: retire the vendor pair, then apply the pantry one.
- **windsurf — removed**: the operator dropped it (renamed to Devin, not used; stale
  `windsurf.list` + key being removed from the machine). Add **no** windsurf/devin feed.
- **mx** and **debian** sources: system — not pantry's.
- **No sudo in this run**: write definitions + tests, run read-only audit, and print the
  exact operator commands for the machine migration (per feed: remove the vendor source
  file + key, then `sudo /development/pantry/target/release/pantry feeds apply <id>`).

## Handoff to flash

1. For each of the 8 ids: verify the live key's fingerprint
   (`gpg --show-keys --with-fingerprint <keyfile>`), write `feeds/<id>.toml` with the exact
   uri/suites/components/archs from the source file, the key material inline, the
   fingerprint(s), `paid = false`, and `packages = ["<installed package(s)>"]`.
   `apply` refuses an existing unmanaged source with the same URI — that is expected until
   the vendor file is retired (the operator does that).
2. Add every new file to `load_embedded()` in `src/feeds.rs`; add a parse test for them
   (the committed-feeds test); `cargo test --offline` passes; bump to `v0.3.0`; tag.
3. Run `pantry feeds audit` (read-only) — each new feed must report
   `declared / present / key-matches`; regenerate `docs/feeds-audit-sample.txt` (label it
   as before the vendor-file retirement) and the committed-feeds table in `docs/feeds.md`.
4. In `## Result`, list the exact per-feed operator commands (backup + remove vendor file
   + key, then `pantry feeds apply <id>`; revert = restore the vendor files).
5. Commit rule: work commits first, then the note move + roadmap tick (story 09) as
   `handoff: <slug> done`, push.

## Commit rule

The result is committed **in this repo, one commit per handoff**: the work commit(s) first
(code/docs/packages), then the note move to `handoffs/done/` (with its `## Result`) plus the
roadmap tick as a separate commit — `git commit -m "handoff: 2026-12-19-09-flash-feeds-migration done"`.
Never squash the two together and never leave the result uncommitted. Push to `origin main`.

## Result

Done. Feeds batch 2 declares the eight free third-party apt sources that were still
vendor-managed on the workstation and verifies every fingerprint against the live key
files; Docker stays declared and is migration-only.

- **Feeds**: `feeds/google-chrome.toml`, `feeds/sublime-text.toml`, `feeds/vscode.toml`,
  `feeds/dbeaver.toml`, `feeds/claude-desktop.toml`, `feeds/cloudflared.toml`,
  `feeds/charm.toml`, `feeds/codelite.toml` — each with the exact live
  URI/suites/components/archs, the vendor key inline (binary keys converted to ASCII armor
  with identical key bytes), all primary-key fingerprints, `paid = false`, and the
  installed package names. `sublime-text` declares all three certificates in its vendor
  keyring; `codelite`'s key was taken from the live
  `/etc/apt/trusted.gpg.d/codelite-repo-key.asc` (its vendor `.list` has no `Signed-By`).
  No windsurf/devin feed was added; stale `windsurf.list` is already absent from
  `/etc/apt/sources.list.d/`.
- **Code**: `src/feeds.rs` embeds all 10 definitions in `load_embedded()`, allows empty
  `components`/`archs` (flat / unrestricted repos; `render_sources` omits those deb822
  lines), and `pantry feeds audit` now consults the global trusted keyring for sources
  without `Signed-By` (matching apt) and reports matching key paths. Tests extended: all 10
  committed feeds parse + fingerprint-check, embedded list covers every `feeds/*.toml`,
  flat repo rendering, trusted-keyring audit fallback. `cargo test --offline --locked`: 33
  pass. Version bumped to `0.3.0`; tag `v0.3.0` on work commit `32b89d7`.
- **Audit (read-only, before vendor-file retirement)**: 10 declared feeds, all
  `declared / present / key-matches / enabled`; unmanaged sources reduced to
  `debian.sources` and `mx.sources`. Sample: `docs/feeds-audit-sample.txt`;
  committed-feeds table in `docs/feeds.md`; note in `docs/index.md`.
  `pantry feeds apply <id> --dry-run` still refuses each of the 9 unretired vendor sources
  with the expected unmanaged-conflict message until the operator retires them.
- **Operator commands (no sudo was run here)**: for each feed below, run the block; it
  backs up the vendor source + key under
  `/var/backups/pantry/vendor-feeds-2026-12-19/<id>/`, removes them, then runs
  `pantry feeds apply <id>` (which prints the `apt update`/`apt install` next steps).
  Revert block restores the vendor files after `pantry feeds remove <id>`.

### google-chrome
```sh
sudo install -d /var/backups/pantry/vendor-feeds-2026-12-19/google-chrome
sudo cp -a /etc/apt/sources.list.d/google-chrome.sources /usr/share/keyrings/google-chrome.gpg /var/backups/pantry/vendor-feeds-2026-12-19/google-chrome/
sudo rm /etc/apt/sources.list.d/google-chrome.sources /usr/share/keyrings/google-chrome.gpg
sudo /development/pantry/target/release/pantry feeds apply google-chrome
```
revert:
```sh
sudo /development/pantry/target/release/pantry feeds remove google-chrome
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/google-chrome/google-chrome.sources /etc/apt/sources.list.d/
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/google-chrome/google-chrome.gpg /usr/share/keyrings/
```

### sublime-text
```sh
sudo install -d /var/backups/pantry/vendor-feeds-2026-12-19/sublime-text
sudo cp -a /etc/apt/sources.list.d/sublime-text.sources /etc/apt/keyrings/sublimehq-pub.asc /var/backups/pantry/vendor-feeds-2026-12-19/sublime-text/
sudo rm /etc/apt/sources.list.d/sublime-text.sources /etc/apt/keyrings/sublimehq-pub.asc
sudo /development/pantry/target/release/pantry feeds apply sublime-text
```
revert:
```sh
sudo /development/pantry/target/release/pantry feeds remove sublime-text
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/sublime-text/sublime-text.sources /etc/apt/sources.list.d/
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/sublime-text/sublimehq-pub.asc /etc/apt/keyrings/
```

### vscode
```sh
sudo install -d /var/backups/pantry/vendor-feeds-2026-12-19/vscode
sudo cp -a /etc/apt/sources.list.d/vscode.list /usr/share/keyrings/microsoft.gpg /var/backups/pantry/vendor-feeds-2026-12-19/vscode/
sudo rm /etc/apt/sources.list.d/vscode.list /usr/share/keyrings/microsoft.gpg
sudo /development/pantry/target/release/pantry feeds apply vscode
```
revert:
```sh
sudo /development/pantry/target/release/pantry feeds remove vscode
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/vscode/vscode.list /etc/apt/sources.list.d/
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/vscode/microsoft.gpg /usr/share/keyrings/
```

### dbeaver
```sh
sudo install -d /var/backups/pantry/vendor-feeds-2026-12-19/dbeaver
sudo cp -a /etc/apt/sources.list.d/dbeaver.list /usr/share/keyrings/dbeaver.gpg.key /var/backups/pantry/vendor-feeds-2026-12-19/dbeaver/
sudo rm /etc/apt/sources.list.d/dbeaver.list /usr/share/keyrings/dbeaver.gpg.key
sudo /development/pantry/target/release/pantry feeds apply dbeaver
```
revert:
```sh
sudo /development/pantry/target/release/pantry feeds remove dbeaver
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/dbeaver/dbeaver.list /etc/apt/sources.list.d/
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/dbeaver/dbeaver.gpg.key /usr/share/keyrings/
```

### claude-desktop
```sh
sudo install -d /var/backups/pantry/vendor-feeds-2026-12-19/claude-desktop
sudo cp -a /etc/apt/sources.list.d/claude-desktop.list /usr/share/keyrings/claude-desktop-archive-keyring.asc /var/backups/pantry/vendor-feeds-2026-12-19/claude-desktop/
sudo rm /etc/apt/sources.list.d/claude-desktop.list /usr/share/keyrings/claude-desktop-archive-keyring.asc
sudo /development/pantry/target/release/pantry feeds apply claude-desktop
```
revert:
```sh
sudo /development/pantry/target/release/pantry feeds remove claude-desktop
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/claude-desktop/claude-desktop.list /etc/apt/sources.list.d/
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/claude-desktop/claude-desktop-archive-keyring.asc /usr/share/keyrings/
```

### cloudflared
```sh
sudo install -d /var/backups/pantry/vendor-feeds-2026-12-19/cloudflared
sudo cp -a /etc/apt/sources.list.d/cloudflared.list /usr/share/keyrings/cloudflare-main.gpg /var/backups/pantry/vendor-feeds-2026-12-19/cloudflared/
sudo rm /etc/apt/sources.list.d/cloudflared.list /usr/share/keyrings/cloudflare-main.gpg
sudo /development/pantry/target/release/pantry feeds apply cloudflared
```
revert:
```sh
sudo /development/pantry/target/release/pantry feeds remove cloudflared
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/cloudflared/cloudflared.list /etc/apt/sources.list.d/
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/cloudflared/cloudflare-main.gpg /usr/share/keyrings/
```

### charm
```sh
sudo install -d /var/backups/pantry/vendor-feeds-2026-12-19/charm
sudo cp -a /etc/apt/sources.list.d/charm.list /etc/apt/keyrings/charm.gpg /var/backups/pantry/vendor-feeds-2026-12-19/charm/
sudo rm /etc/apt/sources.list.d/charm.list /etc/apt/keyrings/charm.gpg
sudo /development/pantry/target/release/pantry feeds apply charm
```
revert:
```sh
sudo /development/pantry/target/release/pantry feeds remove charm
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/charm/charm.list /etc/apt/sources.list.d/
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/charm/charm.gpg /etc/apt/keyrings/
```

### codelite
```sh
sudo install -d /var/backups/pantry/vendor-feeds-2026-12-19/codelite
sudo cp -a /etc/apt/sources.list.d/codelite.list /etc/apt/trusted.gpg.d/codelite-repo-key.asc /var/backups/pantry/vendor-feeds-2026-12-19/codelite/
sudo rm /etc/apt/sources.list.d/codelite.list /etc/apt/trusted.gpg.d/codelite-repo-key.asc
sudo /development/pantry/target/release/pantry feeds apply codelite
```
revert:
```sh
sudo /development/pantry/target/release/pantry feeds remove codelite
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/codelite/codelite.list /etc/apt/sources.list.d/
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/codelite/codelite-repo-key.asc /etc/apt/trusted.gpg.d/
```

### docker
```sh
sudo install -d /var/backups/pantry/vendor-feeds-2026-12-19/docker
sudo cp -a /etc/apt/sources.list.d/docker.sources /etc/apt/keyrings/docker.asc /var/backups/pantry/vendor-feeds-2026-12-19/docker/
sudo rm /etc/apt/sources.list.d/docker.sources /etc/apt/keyrings/docker.asc
sudo /development/pantry/target/release/pantry feeds apply docker
```
revert:
```sh
sudo /development/pantry/target/release/pantry feeds remove docker
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/docker/docker.sources /etc/apt/sources.list.d/
sudo cp -a /var/backups/pantry/vendor-feeds-2026-12-19/docker/docker.asc /etc/apt/keyrings/
```

- **Output**: `/development/pantry` — `feeds/*.toml` (8 new + existing `docker`,
  `microsoft-edge`), `src/feeds.rs`, `Cargo.toml`/`Cargo.lock`, `docs/feeds.md`,
  `docs/feeds-audit-sample.txt`, `docs/index.md`, `roadmap/ROADMAP.md`, this note at
  `handoffs/done/2026-12-19-09-flash-feeds-migration.md`.

Usage: 3616386 tokens total; $0.091942
