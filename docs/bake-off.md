# S0.75 — Soar / Soarpkgs bake-off

**Date:** 2026-11-28 · **Method:** primary docs + package format + package list, all fetched
live from `github.com/pkgforge/soar` and `github.com/pkgforge/soarpkgs`. **Not a runtime
test** — nothing was installed; every capability below is from the public surface, and the
one thing worth confirming at runtime is called out in §7.

## Verdict

**Adopt Soar for the release-asset layer. Pantry shrinks to a thin reporter + the apt-feed
lifecycle.** Soar already covers every release-asset capability the plan was going to build,
including the two we believed were our unexploited ground — transactional rollback and
ownership-aware removal — plus declarative `packages.toml` and profiles (which supersede the
profiles we already dropped). "I prefer my own manifest" is now answered: the manifest
already exists, is signed, and is better tested than ours would be.

The only genuinely-ours engine that remains is the **apt-feed lifecycle** — Soar does not
touch apt by design ("no distribution packages touched"), and metapac does not yet manage
apt repos (its own PR #234 says so). That, plus the read-only apt report, is pantry.

## 1. Capability pass/fail (per S0.75 criterion)

| Criterion | Result | Evidence |
|---|---|---|
| Asset selection | **PASS** | `[source]` templated URL or release-asset glob, `${version}`/`${arch}` only, per-host override |
| Install mapping | **PASS** | `[source.install]` maps archive paths → destinations, per-host override |
| arm64 coverage | **PASS** | `[host].supported` = `x86_64-linux`, `aarch64-linux`, `riscv64-linux`; `[arch]` maps `aarch64 → arm64` |
| Checksums | **PASS** | BLAKE3 (verification) + SHA-256 (forge cross-check) per host, in the version file |
| Signed metadata | **PASS** | minisign-signed index, public key in `keys/`; hash and signature checked **independently** |
| AppImage / zsync delta | **PASS** | "Delta updates — AppImages advertising a zsync feed update by fetching only the parts that changed" |
| Collision handling | **PASS** | Removal "unlinks only what points back into it"; a man page/completion installed by the distro is left alone |
| Rollback / downgrade | **PASS** | `soar install <pkg>@<version>`; `soar update --keep` holds current; on failed update it **backs up and restores the previous version** (`docs/update.md` "Backup and Recovery") |
| Removal receipts | **PASS** | Package DB tracks installs; `soar remove` unlinks its own files, leaves foreign ones |
| Declarative + profiles | **PASS** | `~/.config/soar/packages.toml` + `soar apply` + `soar defpackages`; `[profile.<name>]` root_path |
| apt / dpkg | **N/A (out of scope by design)** | Soar never touches distribution packages |
| Adopts existing installs | **FAIL (migration needed)** | Soar manages what *it* installed under `~/.local/share/soar`. It will not discover `~/.local/bin` binaries or `~/Apps` AppImages — each is re-installed via `soar install`, then the old copy retired |

## 2. Coverage of the actual tool list

| Tool | In soarpkgs? | Disposition |
|---|---|---|
| fzf, just, lazygit, ripgrep, yazi, zellij, rclone | ✓ | `soar install`, done |
| pinta | ✓ | `soar install pinta` (AppImage) |
| fastfetch, neovim, deno, sourcegit, rpi-imager, arduino-ide | ✗ | one `pkg.toml` each — add to a pantry soar repo or contribute upstream |
| filezilla, freefilesync, processing | ✗ | vendor tarball/dir — a `static` pkg with install mapping; edge cases, evaluate individually |
| flameshot | ✗ | AppImage inside a zip — edge; or take the deb and treat as apt |
| tor-browser | ✗ | internal updater + proprietary terms — stays `manual` |
| dbeaver, vscode, docker, sublime, charm, claude-desktop, cloudflared, codelite, windsurf, google-chrome, mx | n/a | **apt-feed, not Soar's domain** — this is pantry's feed layer |

## 3. What pantry must still build (the real gaps)

Per the S0.75 decision rule — "name, per failing capability, either the Soar issue/PR to
follow or the specific pantry code that must exist":

1. **apt-feed lifecycle.** No Soar issue to follow (out of scope by design, and metapac PR
   #234 confirms it's an open gap there too). Pantry builds `feeds {audit,add,remove}`:
   deb822 `.sources` + fingerprint-pinned keyring, ownership-scoped, dual-key rotation,
   removal that never claims to uninstall dpkg packages. This is **the** pantry engine.
2. **Read-only apt report.** `pantry status`'s apt column — `apt list --upgradable` /
   `dpkg-query` wrapper. Thin, no resolver.
3. **The ~8 missing packages.** Not a failing capability, a coverage gap. Two options:
   (a) contribute `pkg.toml` files upstream to soarpkgs (PRs, benefits everyone, reviewed
   there), or (b) run a small pantry **soar-format** repo for just these. Either way it is
   a *soar repo*, not a new channel format.

## 4. What this means for the plan (stages collapse)

- **S0** (AppImage stable path) — mostly obsolete: Soar handles AppImage install + desktop
  integration + zsync. The work becomes *migrating* the four AppImages into Soar.
- **S0.5** (feeds audit) — unchanged, still pantry's, still the cheapest first feature.
- **S0.75** — this document. **Done: adopt.**
- **S1** (transactional client) — **dropped**: Soar has the transaction, backup/restore,
  receipts.
- **S2** (split registry, publish channel) — **replaced**: publish a small soar-format repo
  for the missing ~8 tools (or contribute upstream), not a new registry/client.
- **S3** (CI) — **replaced**: soarpkgs already has `sbuild validate/hashfill/audit` + signed
  index in CI.
- **S4** (spread) — **replaced**: Soar is already the spread mechanism and the bootstrap.
- **S5** (issue→recipe) — unchanged in spirit, but the "recipe" is a soarpkgs `pkg.toml` PR.

Net: pantry becomes ~two small things (the report, the feed manager) plus a possible small
soar-format repo — not a channel + client + CI stack.

## 5. The one thing to confirm at runtime

All of the above is the documented surface. A 30-minute live check would close it: install
the Soar binary into a throwaway prefix, `soar install ripgrep`, `soar install pinta`,
confirm desktop entry + `--version`, force an update failure and confirm backup-restore,
then `soar remove` and confirm only its own files went away. That is the difference between
"documented" and "verified", and it is worth doing before we migrate the real machine.

## 6. Sources

- https://github.com/pkgforge/soar — README (features, usage, install)
- https://soar.qaidvoid.dev — docs nav + `docs/*.md` (package-management, install, remove, update, profiles, declarative, maintenance)
- https://github.com/pkgforge/soarpkgs — README + `docs/FORMAT.md` (pkg.toml, version file, verification, tooling)
- https://github.com/ripytide/metapac — PR #234 ("apt repos are not yet managed")
