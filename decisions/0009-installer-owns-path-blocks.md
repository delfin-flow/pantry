# 0009 — the installer owns the PATH blocks and the soar dependency check; `pantry setup` removed

- **Date:** 2026-12-27
- **Status:** current

## Decision

Supersedes the `pantry setup --bin-dir` mechanism of decision 0008: **`install.sh` itself**
writes the guarded, marked PATH blocks into `~/.profile` (the pantry bin dir and
`~/.local/share/soar/bin`) and checks whether `soar` — the dependency pantry delegates
release-asset packages to — is on PATH. When it is missing it prints soar's install command
(or installs soar itself with `--with-soar`). The `pantry setup` subcommand is removed;
`pantry status` and the one-line self-check keep reporting the PATH state (`Setup` section,
hint: re-run the installer).

## Why

The installer is the single lifecycle channel (0008); the binary needs no write-profile
command. PATH setup and dependency notice belong where installation happens.

## Consequences

- `pantry setup` is gone (unknown command); `src/setup.rs` becomes `src/path.rs`
  (diagnostic reporting only).
- `install.sh` still uninstalls its own PATH block (`--uninstall`); the soar bin block stays.
- The rest of decision 0008 stands (`install.sh` install/uninstall; `pantry upgrade`
  self-update).
