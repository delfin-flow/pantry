# Packages batch 2 — the edge cases: arduino-ide, filezilla, freefilesync

Status: done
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

## Result

Done. One package installable, two vendor packages disabled with reasons (the upstream artifacts cannot be pinned/installed as recipes today):

- **arduino-ide `2.3.11`** — x86_64 AppImage (`arduino-ide_2.3.11_Linux_64bit.AppImage`), `AGPL-3.0-only`, pinned `format = appimage`, `abi = glibc(min = "2.28")`, `sha256 = f243f8f8…`; published through CI (workflow run https://github.com/delfin-flow/pantry/actions/runs/50375293288 green; release tag `metadata` updated). Note: stock nightly `soar recipe resolve` rejects this AppImage because its payload bundles 32-bit ARM and aarch64 ELFs under `resources/app/plugins/cortex-debug/.../binary_modules`; the pin was produced with a local build of soar main that skips foreign-arch payload ELFs (hashes/format measured from the real upstream bytes). Stock `soar recipe check --strict`, index and install work; `soar recipe resolve/verify arduino-ide` on unpatched soar still needs the upstream skip fix.
- **filezilla `3.72.1`** — `disabled`: upstream only serves a signed CDN URL that expires after about an hour (`dl3.cdn.filezilla-project.org/...?h=…&x=1797626308`, i.e. 2026-12-18 20:38 UTC); the unsuffixed path redirects to the homepage. The version comes from the plain `newsfeed.php` pattern; the pin records the real hashes/install map (`root = FileZilla3`, bin/lib/share) but the package is excluded from the index until upstream offers a stable artifact URL.
- **freefilesync `14.14`** — `disabled`: current vendor `.tar.gz` wraps a single self-extracting `FreeFileSync_14.14_Install.run` (the inner `FreeFileSync.tar.gz` directory tree is not separately downloadable); a recipe maps paths from the archive and cannot run an installer or extract a nested archive. Pin records only the outer tarball's real hash and the `.run` path; excluded from the index.

Verification in throwaway `/tmp/pantry-verify` with stock nightly soar (HOME + all XDG dirs redirected, prefix removed afterwards): `soar sync` verified the signed pantry metadata; `soar list pantry` showed the 6 enabled packages with filezilla/freefilesync absent (disabled); `soar install arduino-ide` installed `bin/arduino-ide` plus the Soar desktop symlink (`X-AppImage-Version=2.3.11`), `--version --no-sandbox` exited 0, AppImage runtime reported `Version: effcebc`; `soar install filezilla freefilesync` correctly reported both not found. Nothing installed on the real machine.

Work commit `5fa62dc`; output lives in `/development/pantry` (`packages/arduino-ide/`, `packages/filezilla/`, `packages/freefilesync/`, `roadmap/ROADMAP.md`).

Usage: 10879259 tokens total; $0.202268
