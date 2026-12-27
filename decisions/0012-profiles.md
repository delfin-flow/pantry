# 0012 — Profiles: shared signed app/version policies

- **Date:** 2026-12-27
- **Status:** current

## Decision

**Profiles** are shared TOML policy files `<id>.toml`:

```toml
version = "3"                    # optional revision label
[channels]
soar  = ["acme-work"]            # Soar repositories the profile requires
feeds = ["acme-tools"]           # pantry feed ids the profile requires
[pin]
missioncenter = "1.2.0"          # desired version of an end app
[audit]
ignore = ["~/.local/bin/pi"]
```

**Discovery**: `~/.config/pantry/profiles/` (local: hand-placed, config management, a git
checkout) and `~/.local/share/soar/packages/*/share/pantry/profiles/` (installed by a Soar
channel package). The second is the **cheapest signing**: the channel's own metadata is
minisign-signed and the artifact is hash-pinned when Soar installs the profile package, so
pantry adds no crypto and no keys. A local profile shadows an installed one with the same id.

**Selection**: host config `[profile] active = ["base", "acme"]` — later entries win on
conflicts; the host config's own `[pin]` / `[audit] ignore` (the most local layer) win over
every profile.

**Commands**: `pantry profile list | show <id> | test <id> | apply <id> [--dry-run]`.
`apply` evaluates each pin (installed state from `soar info -j` and `dpkg-query`; availability
from `soar query <pkg> -j`; apt fallback via `apt-cache policy`), then delegates: Soar gets
`soar install <pkg>@<version>:<repo>`; apt is printed as a manual
`sudo apt-get install <pkg>=<version>`. `pantry status` reports the active profile's pin
states; `pantry audit` uses the effective ignore/pin policy.

**Precedence ("anything added later wins")**: profile channels (later in the profile's
`soar` list wins) > other configured Soar repositories (later in `soar repo list` wins) >
the `pantry` default channel > apt feeds. Pins always name end packages (decision 0011).

## Why

A company shares one desired app set + versions across its people; riding the existing
channel trust gives signing for free. "Later wins" matches how layers get added (a new
profile/channel overrides what was there before; the local host config is the last word).

## Consequences

- No new crypto: the signature is the channel metadata's minisign signature + the artifact
  hash the index pins; local profile files are the user's own trusted config.
- `soar install <pkg>@<ver>:<repo>` relies on Soar's package-query grammar
  (`family/name@version:repo`).
- apt version locking stays apt's business — printed as a manual command, never executed.
- Missing profiles/channels are reported (`profile list`/`show`, `status`), not fatal;
  `profile apply` exits 1 when a delegate fails or an entry stays manual/unavailable.
