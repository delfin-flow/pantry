# 0022 — Profile discovery layout, revision signal, channel checks, library semantics

- **Date:** 2027-01-02
- **Status:** current

## Decision

1. **Discovery layout.** Channel-installed profiles are read from the package roots Soar
   itself reports: `soar info -j` exposes each installed package's `installed_path`
   (`<root>/<pkg>-<version>-<hash>`), and the parent dir is the packages root, so a
   configured/custom Soar root is followed. When `soar` is unavailable or reports no
   installed packages, Soar's default root `~/.local/share/soar/packages` is the fallback.
   A package's `share/` sits at its package-dir root, so profiles live at
   `<installed_path>/share/pantry/profiles/*.toml`. Local profiles in
   `$XDG_CONFIG_HOME/pantry/profiles` shadow installed ones with the same id.
2. **Duplicate installed profile ids are reported, never silent.** When two installed
   channel packages provide the same profile id, the first in sorted package order is used
   and a `conflict:` warning names both paths (`profile list`/`show` and `profile test`).
3. **Profile revision is surfaced.** When a local profile shadows an installed one with a
   different `version` label, the report notes the shadowed revision
   (`note: local profile '<id>' version <v> shadows installed version <v2>`).
4. **Required channels are checked by `profile test`.** `profile test <id>` reports each
   required Soar repo / pantry feed (as `profile show` does) and exits `1` when a required
   channel is missing; `profile apply` exits `1` when manual/unavailable entries remain or
   a delegate fails.
5. **Library packages follow the app rules** (per 0016 and 0018): pins, channel locks and
   shadow reporting are name-agnostic; the printed removal hint is the owning channel's own
   command.

## Why

The 2027-01-02 testing review (TS-02, TS-03, TS-04) found the installed-profile path was an
unasserted guess, duplicate installed ids silently first-win, the `version` field was
parsed but never compared, channel existence was reported but never asserted by `test`, and
library pin/shadow semantics were untested/undefined. This fixes the contract so tests can
lock it.

## Consequences

- `profile list` shows the version label and any shadow/conflict notes.
- Discovery stays in one component helper so the layout is asserted in one place.
