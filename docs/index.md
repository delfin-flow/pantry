# docs — index

| File | What it is |
|---|---|
| `plan.md` | **The design (final, closed form)** — three channels, one dispatcher, one repo; architecture; the three tasks; the feed engine; trust model; out of scope; open items. |
| `bake-off.md` | **Why Soar** — the S0.75 bake-off: capability pass/fail, coverage of the tool list, the remaining pantry gaps, the runtime check that has since passed (2026-12-18). |
| `feeds.md` | Feed registry schema (`feeds/<id>.toml`), trust anchors/key material, committed feeds, `pantry feeds audit` and `apply`/`remove` semantics. |
| `upgrade.md` | `pantry upgrade` dispatcher — which owner runs which command, `--yes`/`--dry-run`, feeds audit-only rule. |
| `feeds-audit-sample.txt` | Sample `pantry feeds audit` report from the x86_64 workstation (2026-12-18) — Docker present/key-matches, Microsoft Edge declared/absent, unmanaged sources. |
| `feeds-apply-sample.txt` | Sample `pantry feeds apply`/`remove` dry-run output from the x86_64 workstation (2026-12-18) — Edge would write two scoped files, Docker unmanaged conflict refused. |
| `status-sample.txt` | Sample `pantry status` report from the x86_64 workstation (2026-12-18) — Soar missing (shown as not installed), apt upgradable set, feeds stub. |
| `upgrade-sample.txt` | Sample `pantry upgrade --dry-run` output from the x86_64 workstation (2026-12-18) — Soar + apt commands and the feeds audit, nothing run. |
| `pi-status-sample.txt` | Sample `pantry status` output from the aarch64 Pi (`rasptv`, Debian 13 trixie, 2026-12-18) — aarch64 release binary, Soar not installed, apt + feeds report. |

## Verification record

The live Soar check (BAKE-OFF §5) passed on 2026-12-18 in a throwaway `/tmp` prefix:
`soar sync`, `soar install ripgrep`, `soar install pinta`, a forced update failure that left
the previous version intact, and `soar remove` removing only its own links. Nothing was
written outside the prefix; the prefix was removed. (Recorded in `~/Apps/cleaning.md` on the
workstation.)

Second arm device on the desk: **Raspberry Pi Zero 2 W** (quad-core aarch64, 512 MB RAM) — recorded 2026-12-18, not yet exercised. `rasptv-headless` (192.168.0.96) is powered off — expected.

Pi validation (2026-12-18, story 08): `rasptv` (Raspberry Pi 4 Model B, `aarch64`, Debian
GNU/Linux 13 trixie — not Raspberry Pi OS as previously assumed) pulled the repo to
`/development/pantry` and ran the `pantry-aarch64-linux` v0.2.0 release binary (sha256 OK):
`pantry status` exited 0 (Soar not installed, 1978 dpkg packages, 103 upgradable, feeds:
`debian`/`raspi` unmanaged) and `pantry upgrade --dry-run` exited 0. In a throwaway
`/tmp/pantry-soar-test` prefix with `soar` v0.14.2 and the pantry aarch64 metadata,
`soar install arduino-ide` / `pinta` reported `Package … not found` / `No packages to
install` and exited 0 (both are absent from the aarch64 index); the prefix was removed.

Real-machine migration (2026-12-18, story 05): `soar` v0.14.2 installed at
`~/.local/bin/soar` with `~/.config/soar/config.toml` (`~/.config/soar/soar.stav` also
written for nightly builds) and the signed `pantry` + `soarpkgs` repositories; `soar install
pinta arduino-ide rpi-imager sourcegit` installed all four under `~/.local/share/soar` with
`*-soar.desktop` entries. The old `~/Apps` AppImages, their desktop entries and the
`run-rpi-imager.sh` wrapper were removed (backed up under
`/development/pantry/backups/2026-12-18-appimage-migration/`, not committed) and the four
`apps.yml` entries dropped.

**Known third-party issue (workaround in place, 2026-12-18):** soar v0.14.2
`soar info --count` fails (`soar::error`, `database error: nul byte found in provided data`)
while `soar info` and `soar info --json` work. `pantry status` counts the `items[]` of
`soar info --json` as a fallback; fix upstream later.
