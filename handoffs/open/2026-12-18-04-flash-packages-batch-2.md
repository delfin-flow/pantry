# Packages batch 2 — the edge cases: arduino-ide, filezilla, freefilesync

Status: open
Date: 2026-12-18
Model: flash
Agent/Skill: developer
Project: /development/pantry
Source session: flash (pantry bootstrap, 2026-12-18)

## Task

Add the remaining three of the ~8 soarpkgs gaps whose artifacts are not plain static
binaries: **arduino-ide** (AppImage, x86_64 only), **filezilla** and **freefilesync**
(vendor tarballs / directory trees with install maps).

## Why this model

Mostly recipe-shaping with real install-map edge cases; flash, escalate only if an upstream
artifact cannot be expressed as a recipe.

## Context gathered

- Repo `/development/pantry`; format stav (`decisions/0002-package-format-is-stav.md`,
  https://github.com/pkgforge/soarpkgs/blob/main/docs/FORMAT.md); package tree and CI from
  notes 01–02.
- **arduino-ide** — `arduino/arduino-ide`: AppImage `arduino-ide_*_Linux_64bit.AppImage`
  (x86_64 only → declare only x86_64; arm absent, never built). Current local copy:
  `~/Apps/arduino-ide_2.3.11_Linux_64bit.AppImage`.
- **filezilla** — vendor binary tarball from filezilla-project.org (not GitHub); needs a
  non-github `update` strategy (`update html { url … pattern … }`) and an archive with an
  install map. Installed locally at `/opt/FileZilla3` (3.70.5, stale — see
  `~/Apps/PENDING.md`); upstream was 3.72.1 on 2026-11-28.
- **freefilesync** — vendor tarball from freefilesync.org (not GitHub); local
  `/opt/FreeFileSync` 14.9 stale; upstream 14.13 on 2026-11-28. The tarball ships its own
  `uninstall.sh` — the recipe should not install that as a command.
- Upstream URLs for both vendor apps need a fetch/verify step first (a snippet lookup or
  `curl`); do not guess URLs.

## Handoff to flash

1. Write recipes under `packages/<name>/package.stav`, `soar recipe resolve <name>`,
   `soar recipe check`. For vendor downloads, pin by URL where the file is immutable (a
   versioned path), else prefer a stable upstream page pattern and verify.
2. If an upstream cannot be pinned deterministically (e.g. a moving download URL), mark the
   package `disabled = "reason"` and record why in the note — do not fake a hash.
3. Commit + push; CI publishes the new metadata.
4. Verify in a throwaway prefix: `soar install arduino-ide filezilla freefilesync` — binaries
   launch/`--version` works, install maps land where expected.
5. Tick roadmap story 04; `git mv` this note to `handoffs/done/` with `## Result`.

**Do not**: install these on the real machine here (that is note 05's migration); nothing
outside the repo and `/tmp`.

## Commit rule

The result is committed **in this repo, one commit per handoff**: the work commit(s) first
(code/docs/packages), then the note move to `handoffs/done/` (with its `## Result`) plus the
roadmap tick as a separate commit — `git commit -m "handoff: 2026-12-18-04-flash-packages-batch-2 done"`. Never squash the
two together and never leave the result uncommitted. Push to `origin main`.
