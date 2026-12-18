# Packages batch 1 — neovim, deno, sourcegit, rpi-imager

Status: open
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
