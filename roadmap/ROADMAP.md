# ROADMAP — pantry

Single source of truth for what is planned and in what order. The design is
[`docs/plan.md`](../docs/plan.md); the work queue is `handoffs/open/`.

**Status 2026-12-18:** repo bootstrapped (public, BSD-3-Clause, project artifacts, design
docs); story 01 live — signed metadata release tag `metadata` + `fastfetch` installable from
the pantry Soar repository. Story 02 done — `neovim`, `deno`, `sourcegit`, `rpi-imager`
(x86_64 + aarch64) pinned and published through CI. Story 03 done — Rust CLI skeleton and
`pantry status`, released as tag `v0.1.0` (x86_64 + aarch64 static binaries). Story 04 done —
`arduino-ide` (x86_64 AppImage) published; `filezilla` and `freefilesync` recipes added but
`disabled` (expiring signed URL / self-extracting installer). Story 05 done — the four
`~/Apps` AppImages (`arduino-ide`, `rpi-imager`, `sourcegit`, `pinta`) migrated to Soar
(`pantry` + `soarpkgs`) under `~/.local/share/soar`. Story 06 done — `feeds/*.toml`
registry (`microsoft-edge`, `docker`) and read-only `pantry feeds audit` (key fingerprints
checked in-process; Docker present/key-matches, Edge declared/absent on the workstation).
Story 07 done — `pantry feeds apply` / `remove` write path (scoped `.sources` + key,
unmanaged-conflict guard, paid gate, backups/manifest, dry-run; verified dry-run only on the
workstation, live Edge apply is the owner's manual step). Story 08 done — `pantry upgrade`
dispatcher (Soar + apt delegated, feeds audited only, `--yes`/`--dry-run`) released as tag
`v0.2.0` with x86_64 + aarch64 binaries; Pi (`rasptv`, aarch64 Debian 13) validated with
`pantry status` and unsupported-package absence confirmed. Soar live verification passed
(see `docs/index.md`). Story 09 done — feeds batch 2: `charm`, `claude-desktop`,
`cloudflared`, `codelite`, `dbeaver`, `google-chrome`, `sublime-text` and `vscode` declared
in `feeds/*.toml` with live-verified fingerprints (plus migration-only `docker`); flat /
arch-unrestricted repos supported, audit consults the trusted keyring for sources without
`Signed-By`, released as tag `v0.3.0`. Vendor-file retirement + `pantry feeds apply` and
revert commands are recorded in the handoff Result (operator run, no sudo in the session).
Story 10 opened — architectural drift review against the engineering + methodology
workspaces, plus the fixes from the status report (the audit file was removed 2027-01-02;
its findings live on in decisions 0017–0022 and the 2026-12-19 follow-up).
2026-12-24: all nine vendor apt sources retired by the operator — all 10 declared feeds
are pantry-managed and the self-check is clean (`docs/feeds-audit-sample.txt`). Same day,
packages batch 3: `flameshot` 15.0.0 (x86_64 AppImage) and `tor-browser` 16.0.4 (x86_64 +
aarch64 tarball, `update html` from the torproject JSON feed) added and pinned; both
verified in a throwaway prefix (`flameshot --version` → v15.0.0; tor-browser installs
`Browser/` + `start-tor-browser.desktop`). `filezilla` now wraps the `ivan-hc/FileZilla-appimage` rebuild (pinned
`20261220-013431`; verified in a throwaway prefix: `FileZilla 3.72.1`).
2026-12-26: `jsnetmonitor` 1.0.7 (proprietary vendor AppImage, `update html` from the
budbrain page) added and verified (`jsNetMonitor 1.0.7 (build 1059)`). `ventoy` recipe was drafted from the release tarball and then
retired: soarpkgs already ships `ventoy` 1.1.19-1 as an onelf bundle (commands `ventoy`,
`ventoy-gui`, `ventoy-web`, `ventoy-plugson`, `ventoy-vlnk`, `ventoy-create-persistent`,
`ventoy-extend-persistent` + desktop entries), so the duplicate only added an install
prompt. Also v0.3.9: `pantry setup` puts `~/.local/share/soar/bin` on PATH (`~/.profile`,
guarded and idempotent) and `pantry status` / the self-check warn when it is missing.
v0.4.0 (decision 0008): `install.sh` is the install/uninstall channel (arch detect, release
sha256 verified, installs `~/.local/bin/pantry`, `--uninstall` removes the binary and its
PATH block); `pantry upgrade` now also updates pantry itself (latest release via curl,
sha256 verified in-process, atomic self-replace). v0.4.1 (decision 0009): `install.sh` writes
the PATH blocks itself and reports a missing `soar` dependency (`--with-soar` installs it);
the `pantry setup` subcommand is removed. v0.5.0 (decision 0010): `pantry audit` —
read-only survey of software no channel manages (AppImages, /opt, desktop entries, unmanaged
executables, unmanaged apt sources; flatpak/snap reported not supported), suggestions via
`soar query` (migration command or prefilled request issue link), `[audit] ignore` and
`[pin]` in `~/.config/pantry/config.toml`; `install.sh` runs it last; issue templates added.
  v0.5.1: `pantry config test|fresh|open` (malformed-config hint, example template, editor
  open); decision 0011 — pantry manages end apps/tools only, never libraries or dependency trees.
  v0.6.0 (decision 0012): profiles — shared app/version policies in
  `~/.config/pantry/profiles/` or channel-installed `share/pantry/profiles/`; precedence
  later-wins (profile channels > other soar repos > pantry > apt); `pantry profile
  list|show|test|apply`; host config `[profile] active`; status + audit use the effective
  profile policy. v0.6.1 (decision 0013): a profile pin's version wins over any other
  installed copy and the conflicting copy is reported shadowed (owner removal command
  printed; pantry never removes); coverage pass — more unit + integration tests.
  v0.6.2 (decision 0014): `pantry audit` adds a `Pinned versions (N)` drift section for the
  effective pins (profiles + host config); host `[pin]` stays above profiles and every
  host-vs-profile overlap is reported (`note: host config overrides profile …`) in status,
  audit, `profile show` and `profile apply`.
  v0.6.3: `audit` always lists both `flatpak` and `snap` under `Not supported` (count or
  `not installed`).
  v0.7.0 (decision 0015): per-package channel lock `[channel] pkg = "<repo>"|"apt"` in host
  config and profiles — a locked Soar repo has no fallback to other repos or apt; host
  config overrides profiles and channel overlaps are reported in status/audit/show/apply.
  Decision 0016: libraries may be pinned/channelled/shadowed like apps — the hard boundary is
  no dependency-tree resolution (docs wording updated; no functional change).
  v0.7.1: `pantry audit` also scans `/usr/local/sbin` (was missed; the workstation's
  `/usr/local/sbin/crash-screen` now appears as an unmanaged executable — the crash-guard
  script from the scripting workspace).
  v0.7.2: `audit` scans the standard Debian dirs by default (`~/.local/bin`, `~/.local/sbin`,
  `~/bin`, `/usr/local/bin`, `/usr/local/sbin`) and accepts extra locations via
  `[audit] paths = ["~/…"]` (home-expanded) in the host config.
2027-01-02 — workstation migration closed on the real machine: `~/Apps` removed; the nine
tools (`fastfetch fzf just lazygit nvim rclone rg yazi zellij`) + `deno` installed via Soar
and the stale `~/.local/bin` copies deleted; `tor-browser`, `filezilla`, `ventoy`,
`jsnetmonitor` on Soar (soar v0.15.0, `~/.config/soar/soar.stav`, old `config.toml`
retired); PATH precedence fixed for zsh (`~/.profile` + promote block at the end of
`~/.zshrc`); handoff 2027-01-02-01 (installer zsh-aware) delivered — `install.sh` picks
`~/.zshrc` for zsh. Remaining unmanaged on the workstation: FreeFileSync (`/opt/FreeFileSync` + its `/usr/local/bin` symlinks), Processing
(`~/Desktop/Processing`), `~/Desktop/MissionCenter-1.2.0-x86_64.AppImage`, the manual
`~/.local/bin` tools (`soar pi kubectl uv uvx hover-clock invoice-render md-viewer
memory-alert to-pdf git-filter-repo`) and `/usr/local/bin/{apfs-fuse,apfsutil}`.

| # | Story | Handoff note | Status |
|---|---|---|---|
| 01 | CI signed metadata + signing key + first package (fastfetch) — `soar install` from our repo in a throwaway prefix | `2026-12-18-01-flash-ci-signed-channel.md` | done |
| 02 | Packages batch 1 — neovim, deno, sourcegit, rpi-imager | `2026-12-18-02-flash-packages-batch-1.md` | done |
| 03 | `pantry` CLI skeleton + `pantry status` (Rust single binary, read-only report) | `2026-12-18-03-flash-pantry-status.md` | done |
| 04 | Packages batch 2 — edges: arduino-ide (x86_64 only), filezilla, freefilesync | `2026-12-18-04-flash-packages-batch-2.md` | done |
| 05 | AppImage migration — arduino-ide, rpi-imager, sourcegit, pinta → Soar | `2026-12-18-05-flash-appimage-migration.md` | done |
| 06 | Feeds: `feeds/*.toml` + `pantry feeds audit` (read-only) | `2026-12-18-06-flash-feeds-audit.md` | done |
| 07 | Feeds: `pantry feeds apply` / `remove` (write path, backed up) | `2026-12-18-07-flash-feeds-apply.md` | done |
| 08 | Dispatcher: `pantry upgrade` + arm/Pi validation | `2026-12-18-08-flash-dispatcher-upgrade-arm.md` | done |
| 09 | Feeds batch 2 — declare the free third-party apt sources (google-chrome, sublime-text, vscode, dbeaver, claude-desktop, cloudflared, charm, codelite) + migrate docker; retire vendor source files | `2026-12-19-09-flash-feeds-migration.md` | done |
| 10 | Architectural drift review + status-report fixes (`HELP_UPGRADE` wiring, README, proposal equivalence, commit grammar) | `2026-12-19-10-flash-architectural-drift-review.md` | done |

2027-01-02: the 2027-01-02 architecture/JigsawFlow review findings (AR-27 – AR-46, TS-01 –
TS-06) are delivered: JigsawFlow application shape (decision 0017), channel lock over the
installed repo + repo-vs-repo shadowing (0018), `[audit] paths` recorded (0019), commit
grammar corrected (0020), one TOML parser + fail-closed JSON reader (0021), profile
discovery/version/channel checks and library semantics (0022), CI tool deviation (0023),
hermetic offline tests, installer lifecycle hardening (lock, canonical paths, audit log,
no remote installer piping), and the docs/authority sync (`docs/plan.md`, README, AGENTS,
decisions index). Work queue: `handoffs/open/` is empty.

## Out of scope (deliberate — `docs/plan.md` §8)

building any binary at install time (packaging builds outside the install allowed, decision
0007) · apt/deb stream · artifact mirroring · custom delta protocol · daemon or
tray app · Flatpak/Snap/Homebrew/Nix · owning dpkg state · the `script` recipe kind
(pantry profiles shipped under decision 0012 — in scope).

## Deferred

- **CLI `--json` machine output** for `status`/`feeds audit` — deferred (2026-12-24): no
  consumer exists; it is a new output contract (decision first, inv. 9). Detail:
  `roadmap/followups/2026-12-19-cli-output.md`. `--verbose` exists for `pantry audit` only;
  `--quiet`/global `--verbose` stay deferred until a real consumer asks.
- **AR-05 typed error enum** — not planned; trigger to revisit is parser growth. Detail:
  the 2026-12-19 architecture-review followup (`roadmap/followups/2026-12-19-architecture-review.md`);
  the original audit file was removed 2027-01-02.
- Refreshing `delfin-flow/projects/README.md` (the org registry) — owner action.
- `FreeFileSync` — stale manual install still on the machine: `/opt/FreeFileSync` (14.9,
  root-owned) plus `/usr/local/bin/freefilesync` and `/usr/local/bin/FreeFileSync` symlinks
  into it (the audit reports `/opt/FreeFileSync`; the symlinks resolve into it so they are
  not double-reported). Upstream ships only a self-extracting `.run`; the recipe
  `packages/freefilesync` stays `disabled` (pinned 14.14). Route if taken up: own AppImage
  packaging repo (decision 0007) or pkgforge/builds. (`FileZilla` is done: `soar install
  filezilla` from the wrapper recipe; `/opt/FileZilla3` and its desktop entry removed.)
- **`missioncenter`** — not pinnable with the current recipe tooling: the stable AppImage
  exists only as a GitLab CI job artifact per release
  (`…/-/jobs/<id>/artifacts/raw/MissionCenter-<ver>-x86_64.AppImage`, plus aarch64); the
  job id is not derivable from the version, GitLab has no stable release-asset URL, and the
  generic package registry carries only `nightly` (rolling → unpinnable). Routes: own
  mirror/packaging repo (decision 0007) or upstream asking for release assets. The manual
  AppImage sits at `~/Desktop/MissionCenter-1.2.0-x86_64.AppImage` for now.
- **`processing`** — recipe drafted (portable zip, x86_64 + aarch64, `update github` on
  `processing/processing4` with `tag = r"processing-\d+-([0-9.]+)"`); blocked at
  `soar recipe resolve` because the zip bundles foreign-arch ELF helpers
  (`Processing/lib/app/resources/modes/java/application/launch4j/bin/ld-armv6hf`, …) and
  the resolver rejects any installed ELF not built for the target arch. The manual install
  sits at `~/Desktop/Processing`; the recipe is not in the repo. Routes: an upstream soar
  fix (check only executable payload ELFs) / exclusion mechanism, or own AppImage packaging
  repo (decision 0007 — the AppImage measurement only checks the bundled loader, payload
  ELFs are not rejected).
