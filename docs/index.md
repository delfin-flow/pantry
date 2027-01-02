# docs — index

| File | What it is |
|---|---|
| `plan.md` | **The design / proposal (single source of truth)** — §1–§10 design: three channels, one dispatcher, one repo; architecture; the three tasks; the feed engine; trust model; out of scope; open items. §11–§17 product framing: proposition, users, user journeys, P0/P1 requirements, behavioural principles, what pantry is not, success criteria (folded 2026-12-21, decision 0005). No separate `proposal.md` (one authority per layer). Amended by decisions 0002 (package format), 0012 (profiles), 0013–0016 (shadowing, audit pins, channel locks, libraries as individual packages) and 0019 (`[audit] paths`). |
| `bake-off.md` | **Why Soar** — the S0.75 bake-off: capability pass/fail, coverage of the tool list, the remaining pantry gaps, the runtime check that has since passed (2026-12-18). |
| `cli.md` | The CLI contract — streams (stdout result / stderr status), exit codes 0/1/2, `error:`/`hint:` grammar, per-subcommand help, `--dry-run` marker, `--` separator, text rules. |
| `feeds.md` | Feed registry schema (`feeds/<id>.toml`), trust anchors/key material, committed feeds, `pantry feeds audit` and `apply`/`remove` semantics. |
| `upgrade.md` | `pantry upgrade` dispatcher — which owner runs which command, `--yes`/`--dry-run`, feeds audit-only rule. |
| `feeds-audit-sample.txt` | Sample `pantry feeds audit` report from the x86_64 workstation (2026-12-24, after the vendor-file retirement) — `<id>  <state>  <owner file>` lines, all 10 feeds pantry-managed; only `debian.sources` and `mx.sources` unmanaged. |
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

Soar install-layout verification (2027-01-02, soar-cli 0.15.0 on the workstation):
`soar info -j` exposes `installed_path` per item under `~/.local/share/soar/packages/
<name>-<version>-<hash>/`, and a package's files (`bin/`, `share/`, `.desktop`) sit at the
package-dir root — confirming that channel-installed profiles are found at
`<installed_path>/share/pantry/profiles/` and that the packages root can be taken from
Soar's own output.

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

**Resolved third-party issue (2026-12-21):** soar v0.14.2 `soar info --count` failed
(`soar::error`, `database error: nul byte found in provided data`) while `soar info` and
`soar info --json` worked; `pantry status` counted the `items[]` of `soar info --json` as a
fallback. Upstream fixed this in soar v0.15.0 (pkgforge/soar commit `3c9a7b3`), so the JSON
fallback was removed and `pantry status` reads `soar info --count` directly.
