# Feeds batch 2 — declare the free third-party apt sources and migrate them to pantry

Status: open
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
