# 0010 — `pantry audit`: read-only survey of unmanaged software

- **Date:** 2026-12-27
- **Status:** current

## Decision

`pantry audit [--verbose]` — a read-only, offline, unprivileged survey of software that no
channel manages: AppImages in the usual hand-install dirs (`~/Desktop`, `~/Downloads`,
`~/Apps`, `~/Applications`, `~/.local/bin`, `~/bin`), `/opt` directories not owned by dpkg,
user desktop entries whose `Exec=` is an absolute path outside dpkg/Soar, executables in
`~/.local/bin`, `~/bin`, `/usr/local/bin` not dpkg-owned (symlinks into dpkg or reported
paths are skipped), unmanaged apt sources (a pointer to `pantry feeds audit`), and
flatpak/snap reported as not supported. Per item: `available: soar install <pkg>` when
Soar's local index (delegated `soar query`) knows the normalised name, otherwise a
prefilled request issue link; `--verbose` adds the candidates tried, the matched package /
repos / versions, a wrong-match issue link and the full request URL. Hand-edited
`~/.config/pantry/config.toml` (`$XDG_CONFIG_HOME/pantry/config.toml`) holds
`[audit] ignore = [...]` (paths or bare names) and `[pin] <package> = "<version>"`
(printed as `soar install <pkg>@<version>` when the channel has that version, otherwise
reported as a missing pin with a request link). `install.sh` runs `pantry audit` as its
last step. Issue templates `.github/ISSUE_TEMPLATE/package-request.yml` and
`audit-suggestion.yml` back the links.

## Why

Installation is the moment a user wants to know what is still outside the channels, and
the audit is a reporter — it prints commands and links, never installs — so a false
suggestion costs a wrong line, not a wrong action. `ignore` covers both wrong matches
(until fixed via the issue link) and deliberate exclusions; `[pin]` records a version the
user wants a channel to carry.

## Consequences

- No network and no root: availability depends on Soar's local DB (skipped with a note when
  soar is not on PATH); dpkg ownership via `dpkg-query` (no matches when it is missing).
- `--verbose` exists for `audit` only; global `--verbose`/`--quiet`/`--json` stay deferred.
- Binaries whose name differs from the package (`rg` for ripgrep, `nvim` for neovim) do not
  auto-match — they get a request link and can be ignored in config by hand.
- Config is hand-edited only (no command writes it); a malformed file fails the audit.
