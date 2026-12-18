# Packages batch 1 — neovim, deno, sourcegit, rpi-imager

Status: done
Date: 2026-12-18
Model: flash
Agent/Skill: developer
Project: /development/pantry
Source session: flash (pantry bootstrap, 2026-12-18)

## Task

Add four package definitions to `packages/` so the ones missing from soarpkgs are installable
from our Soar repository: **neovim**, **deno**, **sourcegit**, **rpi-imager**.

## Why this model

Mechanical: copy the `fastfetch` shape from note 01, adapt URL/asset/install maps — flash.

## Context gathered

- Repo `/development/pantry`; format is stav (`decisions/0002-package-format-is-stav.md`,
  https://github.com/pkgforge/soarpkgs/blob/main/docs/FORMAT.md); CI from note 01 is in
  place (`soar recipe check` → index → json2db → zstd → minisign → GitHub Release).
- Upstreams and what to expect:
  - **neovim** — `neovim/neovim`: release tarball `nvim-linux-<arch>.tar.gz`
    (x86_64 + arm64). Install map needs several paths (binary + `share/nvim/runtime` +
    `lib/nvim`), like `~/Apps/apps.yml` currently records.
  - **deno** — `denoland/deno`: release zip `deno-<arch>-unknown-linux-gnu.zip`
    (x86_64 + aarch64).
  - **sourcegit** — `sourcegit-org/sourcegit`: AppImage `sourcegit-*.linux.amd64.AppImage`
    (x86_64; check whether an arm64 asset exists — if not `arches` only x86_64).
  - **rpi-imager** — `raspberrypi/rpi-imager`: AppImage
    `Raspberry_Pi_Imager-v*-desktop-<arch>.AppImage` (x86_64; check arm64 asset).
- Per-arch is metadata: declare only the arches the upstream actually ships. An app with no
  arm64 asset is absent on arm, not built.
- The operator's `/development` has reference copies for several of these under
  `/development/neovim`? no — check the upstream release assets live with `gh release view`.

## Handoff to flash

1. For each package: `soar recipe new <name> <owner/repo> -m delfinflow`, edit the recipe
   (`update`, `artifact` block per arch, `install`/`install_as`), run `soar recipe resolve <name>`
   to write the pin (never hand-write pins), `soar recipe check`.
2. Commit + push; CI regenerates the signed metadata.
3. Verify each with a throwaway-prefix `soar install <name>` (as in note 01) — binaries run,
   `--version` prints.
4. Tick roadmap story 02; `git mv` this note to `handoffs/done/` with `## Result`.

**Do not** install anything on the real machine; nothing outside the repo and `/tmp`.

## Commit rule

The result is committed **in this repo, one commit per handoff**: the work commit(s) first
(code/docs/packages), then the note move to `handoffs/done/` (with its `## Result`) plus the
roadmap tick as a separate commit — `git commit -m "handoff: 2026-12-18-02-flash-packages-batch-1 done"`. Never squash the
two together and never leave the result uncommitted. Push to `origin main`.

## Result

Done. Four package definitions with tool-resolved pins are in `packages/` and live in the signed channel:

- **neovim** `0.13.0` — x86_64 + aarch64 (`nvim-linux-{x86_64,arm64}.tar.gz`), installs `bin/nvim`, `share/nvim/runtime`, `lib/nvim`; `LICENSE` extra.
- **deno** `2.9.9` — x86_64 + aarch64 (`deno-{x86_64,aarch64}-unknown-linux-gnu.zip`), installs `bin/deno`; `LICENSE` extra.
- **sourcegit** `2026.25` — x86_64 + aarch64 (upstream ships `sourcegit-<ver>.linux.{amd64,arm64}.AppImage`; both arches pinned); `LICENSE` extra.
- **rpi-imager** `2.1.0` — x86_64 + aarch64 (upstream desktop assets are `imager_<ver>_{amd64,arm64}.AppImage`; the `Raspberry_Pi_Imager-v*-desktop-*` name in the note is stale); `LICENSE` extra.

Checks and verification:

- `soar recipe check --strict` passes offline (5 packages, 0 errors, 0 warnings); pins written by `soar recipe resolve` (including arm64 assets).
- Work commit `022c40f` pushed; CI run https://github.com/delfin-flow/pantry/actions/runs/50369700511 green (check, both metadata arches, arm smoke, publish); release https://github.com/delfin-flow/pantry/releases/tag/metadata updated.
- Throwaway `/tmp/pantry-verify` prefix with only `XDG_*`/`HOME` redirected: `soar sync` verified the signed pantry metadata; `soar install` installed all four from `pantry`; `nvim --version` → `NVIM v0.13.0` (runtime parsed from the installed `share/nvim/runtime`), `deno --version` → `deno 2.9.9`, `rpi-imager --version` → `Raspberry Pi Imager v2.1.0`. `sourcegit` is GUI-only with no CLI `--version` (starts and stays up, AppImage runtime runs and extracts, embedded version `2026.25.0.0` / desktop `X-AppImage-Version=2026.25`). Prefix removed; nothing installed on the real machine.
- Output lives in `/development/pantry` (`packages/neovim/`, `packages/deno/`, `packages/sourcegit/`, `packages/rpi-imager/`, `roadmap/ROADMAP.md`).

Usage: 1256026 tokens total; $0.045784
