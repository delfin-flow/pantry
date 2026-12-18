# AppImage migration — arduino-ide, rpi-imager, sourcegit, pinta → Soar

Status: done
Date: 2026-12-18
Model: flash
Agent/Skill: developer
Project: /development/pantry
Source session: flash (pantry bootstrap, 2026-12-18)

## Task

Migrate the four AppImages managed by `~/Apps` into Soar on the workstation, then retire
the old copies: install the Soar binary + our repository on the real machine (default
layout `~/.local/share/soar`), `soar install` the four, verify the desktop entries, remove
the old `~/Apps` AppImages and their `.desktop` entries, and drop the four entries from
`~/Apps/apps.yml`.

## Why this model

Known, repeatable steps with backups and a clear revert path — flash.

## Context gathered

- Repo `/development/pantry`; notes 01–04 provide the signed repo and the package
  definitions (`arduino-ide`, `rpi-imager`, `sourcegit` from notes 02/04; `pinta` is in
  soarpkgs).
- Current state (2026-12-18) in `~/Apps`: `arduino-ide_2.3.11_Linux_64bit.AppImage`,
  `Raspberry_Pi_Imager-v2.0.12-desktop-x86_64.AppImage`,
  `sourcegit-2026.24.linux.amd64.AppImage`, `Pinta-3.1.2-anylinux-x86_64.AppImage`;
  desktop entries in `~/.local/share/applications/` (`pinta.desktop` plus the others);
  `~/Apps/apps.yml` has four `type: appimage` entries; `~/Apps/apps-manage` reads it.
- Soar live verification passed (2026-12-18, throwaway prefix). On a normal install the
  layout is `~/.local/share/soar` and config `~/.config/soar/soar.stav`.
- **Authorisation**: back up every file you will alter first; revertible and safe changes
  are authorised. Backups go to `/development/pantry/backups/2026-12-18-appimage-migration/`
  (desktop files, the removed `apps.yml` block, a manifest of removed AppImages).
- `soar` binary: download the release `soar-x86_64-linux` (v0.14.2) to `~/.local/bin/soar`
  (that is a revertible addition — note it in the Result).

## Handoff to flash

1. Backup step first (desktop files + `~/Apps/apps.yml` + file list).
2. Install `soar` to `~/.local/bin/soar`; write `~/.config/soar/soar.stav` with the
   `repository pantry` block (per-arch `url` match + `keys/minisign.pub`) — until the
   signed repo is live verify `soar repo list` and `soar sync`.
3. `soar install pinta arduino-ide rpi-imager sourcegit`; check `soar info`, the desktop
   entries Soar links, and run each `--version`.
4. Remove the four `~/Apps/*.AppImage` files and the old desktop entries they replace
   (Soar holds its own links); drop the four entries from `~/Apps/apps.yml`.
5. Update `~/Apps/README.md` (the AppImage section) and `NEXT.md` if they mention the old
   files. Commit the repo side (`/development/pantry`); do not commit backups of old bytes.
6. Tick roadmap story 05; `git mv` this note to `handoffs/done/` with `## Result`.

**Revert path**: restore the backed-up desktop files and `apps.yml`, delete the Soar
binary/config, re-download the four AppImages (URLs in `~/Apps/README.md` / `apps.yml`).

## Commit rule

The result is committed **in this repo, one commit per handoff**: the work commit(s) first
(code/docs/packages), then the note move to `handoffs/done/` (with its `## Result`) plus the
roadmap tick as a separate commit — `git commit -m "handoff: 2026-12-18-05-flash-appimage-migration done"`. Never squash the
two together and never leave the result uncommitted. Push to `origin main`.

Usage: 1184512 tokens total; $0.053031

## Result

Done. The four `~/Apps` AppImages are migrated to Soar on the workstation, backed up first:

- Soar v0.14.2 installed at `~/.local/bin/soar`; config `~/.config/soar/config.toml` +
  `~/.config/soar/soar.stav` (per-arch `repository pantry` block with the committed
  `keys/minisign.pub`); repositories `soarpkgs` + `pantry` enabled.
- `soar install pinta arduino-ide rpi-imager sourcegit` → all four under
  `~/.local/share/soar` (`pinta` from soarpkgs, the other three from pantry), desktop
  entries `*-soar.desktop`.
- Removed from `~/Apps`: the four `.AppImage` files, the old desktop entries and the
  `run-rpi-imager.sh` wrapper; the four `apps.yml` entries dropped.
- Backups (not committed — `/backups/` is gitignored):
  `/development/pantry/backups/2026-12-18-appimage-migration/` — `apps.yml`, `README.md`,
  `NEXT.md`, desktop files, `removed-appimages/MANIFEST.txt`.
- Work commit `b7bb06e`; handoff commit `74df366`. Record: `docs/index.md`
  (*Real-machine migration*). (This Result was written after the fact — the completing run
  recorded the outcome in `docs/index.md` and the roadmap but left the note without it.)

Revert path: restore the backed-up desktop files + `apps.yml`, delete the Soar
binary/config, re-download the four AppImages.
