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

## Verification record

The live Soar check (BAKE-OFF §5) passed on 2026-12-18 in a throwaway `/tmp` prefix:
`soar sync`, `soar install ripgrep`, `soar install pinta`, a forced update failure that left
the previous version intact, and `soar remove` removing only its own links. Nothing was
written outside the prefix; the prefix was removed. (Recorded in `~/Apps/cleaning.md` on the
workstation.)

Real-machine migration (2026-12-18, story 05): `soar` v0.14.2 installed at
`~/.local/bin/soar` with `~/.config/soar/config.toml` (`~/.config/soar/soar.stav` also
written for nightly builds) and the signed `pantry` + `soarpkgs` repositories; `soar install
pinta arduino-ide rpi-imager sourcegit` installed all four under `~/.local/share/soar` with
`*-soar.desktop` entries. The old `~/Apps` AppImages, their desktop entries and the
`run-rpi-imager.sh` wrapper were removed (backed up under
`/development/pantry/backups/2026-12-18-appimage-migration/`, not committed) and the four
`apps.yml` entries dropped.
