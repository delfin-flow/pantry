# Make install.sh zsh-aware (PATH blocks beyond ~/.profile)

Status: done
Date: 2027-01-02
Model: flash
Agent/Skill: developer
Project: /development/pantry
Source session: flash (pantry, 2027-01-02)

## Task

`install.sh` writes its guarded PATH blocks (`# soar package bin (pantry setup)` and
`# pantry binary directory (pantry setup)`) into `~/.profile` only. Make the installer
shell-aware: detect the user's login shell and write the blocks into the rc file that shell
actually reads, and make `--uninstall` remove them from wherever they were written.

## Why this model

Mechanical shell + docs change in one script (`install.sh`) plus a throwaway-HOME check —
flash.

## Context gathered

- **The problem** (found on the workstation, 2027-01-02): the user's login shell is
  `/usr/bin/zsh`. zsh reads `~/.zshenv`, `~/.zprofile`, `~/.zshrc`, `~/.zlogin` — **not**
  `~/.profile`. On that machine it only worked because `~/.zshenv` happens to contain
  `. "$HOME/.profile"`; a plain zsh user gets no PATH blocks at all from the installer.
- **Second trap — `.zshrc` prepends after `.profile`**: interactive zsh (new kitty terminal)
  sources `.zshenv` (→ `.profile`, soar bin first) and *then* `~/.zshrc`, whose own
  `export PATH="$HOME/.local/bin:$PATH"` re-prepends `~/.local/bin` ahead of soar bin. The
  fix applied manually on the workstation: the promote-to-front block appended at the **end**
  of `~/.zshrc`:
  ```sh
  case ":$PATH:" in
    ":$HOME/.local/share/soar/bin:"*) ;;
    *) PATH="$HOME/.local/share/soar/bin:$PATH" ;;
  esac
  export PATH
  ```
  So for zsh the block must go into `~/.zshrc` (interactive shells), appended at the end.
- **Current `install.sh`** (commit `4d4aa9b`, v0.7.0-era):
  - `profile="$HOME/.profile"`, `ensure_block()` writes `<marker>` + `case` block;
    `add_path_block()` calls it for `$HOME/.local/share/soar/bin` and the pantry bin dir
    (`$HOME`-relative or literal);
  - block guards check "is the dir already *first*" (promote-to-front, commit `0133db5`);
  - `--uninstall` does `grep -q '^# pantry binary directory (pantry setup)$' "$profile"` +
    `sed -i '/^# pantry binary directory (pantry setup)$/,/^esac$/d'` — `~/.profile` only;
  - the activation hint says `export PATH="$BIN_DIR:$PATH"` regardless of shell.
- **Suggested implementation** (keep it POSIX sh, no new deps):
  1. Detect the login shell: `getent passwd "$(id -un)" | cut -d: -f7` (fallback `$SHELL`,
     then `/bin/sh`). Match the basename.
  2. Choose target file(s):
     - `zsh` → `~/.zshrc` (append at end; covers interactive login + non-login); optionally
       also `~/.zprofile` for login-only? Decide: `~/.zshrc` alone is enough for terminals.
     - `bash` → `~/.profile` (current behaviour; keep).
     - `sh`/other → `~/.profile`, and print a note when the file may not be read.
     - Consider a `PANTRY_PROFILE_FILE` env override for tests / unusual setups.
  3. `--uninstall`: loop over the candidate files (`~/.profile`, `~/.bashrc`, `~/.zshrc`,
     `~/.zprofile`, `~/.zshenv`) and remove the marked pantry blocks wherever found (one
     `sed -i` per file, only when the marker matches). Say which files were touched.
  4. Keep the marker strings exactly (existing machines already carry them; manual blocks
     added on the workstation on 2027-01-02 are compatible).
  5. Activation hint: zsh → `source ~/.zshrc` (or new terminal), bash login → `~/.profile`.
  6. `--help` text + README Install paragraph + `docs/cli.md` PATH wording: "writes the
     guarded PATH blocks to the shell's rc file (`~/.profile` for bash/sh, `~/.zshrc` for
     zsh)", not just `~/.profile`.
- **Verification** (this workstation has `/usr/bin/zsh` and bash; CI runner has bash):
  - Unit-ish: run the installer's block writer in a temp HOME for both shells (or a
    `PANTRY_PROFILE_FILE` override); assert the block lands in the expected file, is
    idempotent, and `--uninstall` removes it; `sh -n install.sh`.
  - End-to-end with the real release (network available): `HOME=$(mktemp -d) sh install.sh`
    with a temp passwd? `getent` is user-based so detection reads the real login shell —
    for the test use the `PANTRY_PROFILE_FILE` / `--profile-file` override if added, or
    verify the zsh path by sourcing the generated block under `zsh -i -c`.
  - No version bump needed for `install.sh`-only changes (raw `main` is what users fetch);
    a `fix:` commit + push is enough. Optionally note in ROADMAP narrative.

## Handoff to flash

1. Read `install.sh` (root) and the related bits of `README.md`, `docs/cli.md`.
2. Implement shell detection + rc-file targeting + `--uninstall` sweep (POSIX sh, marker
   strings unchanged, promote-to-front guard kept).
3. Update docs (README Install, `docs/cli.md` PATH reporting bullet, `--help` text).
4. Verify: `sh -n install.sh`; temp-HOME install/uninstall runs; block written under
   `~/.zshrc` for a zsh user (override env if user-detection can't be faked), idempotent,
   remove works; note the result here → `handoffs/done/` + `## Result`; commit + push.

## Result

`install.sh` now detects the login shell from `getent passwd` (fallbacks: `$SHELL`, `sh`)
and writes the guarded PATH blocks (markers unchanged, promote-to-front guard kept) to
`~/.zshrc` for zsh and `~/.profile` for bash/sh, with a `PANTRY_PROFILE_FILE` override;
`--uninstall` sweeps `~/.profile`, `~/.bashrc`, `~/.zshrc`, `~/.zprofile`, `~/.zshenv`
(plus the override) and removes the pantry block from each file found, reporting them. The
activation hint is now shell-aware. Updated `--help`, `README.md` Install paragraph, and
the `docs/cli.md` PATH-reporting bullet.

Verified: `sh -n install.sh`; full install in a temp HOME with a fake `getent` returning
`/usr/bin/zsh` wrote both blocks to `~/.zshrc` and printed the zsh activation hint;
idempotent rerun left one marker each; `--uninstall` removed the pantry block and kept the
soar block; bash detection wrote `~/.profile`; `PANTRY_PROFILE_FILE` override worked; the
uninstall sweep removed blocks from `.profile`, `.bashrc` and `.zshrc`; sourcing the block
under `zsh` promoted soar bin to the front ahead of an earlier `.local/bin` prepend.

Code: `/development/pantry/install.sh`, docs: `/development/pantry/README.md`,
`/development/pantry/docs/cli.md` (commit `4d9a5f3`).

Usage: 269356 tokens total; $0.015567
