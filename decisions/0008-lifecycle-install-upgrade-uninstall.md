# 0008 — pantry lifecycle: install.sh installs/uninstalls, `pantry upgrade` updates itself

- **Date:** 2026-12-27
- **Status:** current

## Decision

pantry is installed and uninstalled by one shell script in this repo (`install.sh`), fetched
like other CLI installers (`curl -fsSL .../main/install.sh | sh`): it detects the arch,
downloads `pantry-<arch>-linux` + `.sha256` from the release, verifies the checksum, installs
to `${PANTRY_BIN_DIR:-$HOME/.local/bin}/pantry`, and runs `pantry setup --bin-dir <dir>` so
the PATH blocks land in `~/.profile` as part of installation. `install.sh --uninstall`
removes the binary and pantry's own PATH block. `pantry upgrade` checks the latest release
tag (the `releases/latest` redirect via `curl`), verifies the new asset's sha256 in-process
(std-only SHA-256) and replaces its own binary atomically, alongside the Soar and apt
delegations. `pantry setup` also takes `--bin-dir` to add the binary-directory block; the
soar-package block stays.

## Why

Nothing else put `~/.local/share/soar/bin` or the pantry binary's directory on PATH; a CLI
installed with `curl | sh` is expected to make itself usable. Upgrading through the same
release channel keeps the binary self-contained (no package manager owns it) and the same
script uninstalls it.

## Consequences

- Networking for the self-update is delegated to `curl` (pantry carries no HTTP/TLS code);
  the sha256 is computed and verified by pantry itself.
- `pantry upgrade` gains a third entry in its plan and summary — `pantry (self)`; the
  dry-run reports the available release without downloading it.
- A binary in a root-owned directory cannot self-replace — the error names the path and says
  to reinstall with sudo or the installer.
- Decision 0003 (std only) stands: SHA-256 is implemented in-crate, no dependency added.
