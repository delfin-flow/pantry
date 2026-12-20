# Pantry — final design (post-bake-off)

Date: 2026-11-28 · Status: **design settled, repo bootstrapped 2026-12-18 (see `roadmap/ROADMAP.md`); package format in §2–§3 amended by decision 0002** · This file and
`bake-off.md` (the Soar bake-off) live in `docs/`; the pre-pantry tooling (`apps.yml`, `apps-manage`) is still in `~/Apps/`.

This is the closed form of the plan. The pre-bake-off build (channel + client + CI of our
own) is **dropped** — Soar + soarpkgs replace it. What survives is one thin dispatcher and
one small custom engine, fed by one GitHub repo. History of how we got here: the channel
landscape research (`inbox/researches/linux-app-channel-landscape/`), the adversarial
design review (`inbox/researches/pantry-design-review/`), and `docs/bake-off.md`.

---

## 1. The model — three channels, one dispatcher, one repo

```
                    one GitHub repo — "the channel" (facts only, no artifacts in git)
 ┌──────────────────────────────────────────────────────────────────────────────────┐
 │  packages/  →  CI: sbuild resolve · hashfill · audit  →  signed metadata          │
 │                (published to GitHub Releases, per arch)                          │
 │  feeds/     →  feed definitions + public keys + fingerprints (reviewed)          │
 └──────────────────────────────────────────────────────────────────────────────────┘
        │                                        │                          │
        ▼                                        ▼                          ▼
   Soar (release-assets)                  pantry feeds (apt sources)   apt (native, report only)
   install / update / remove              apply / audit / remove       apt list --upgradable
        └──────────────────────┬─────────────────────────────────────────────┘
                               ▼
                    pantry — one thin dispatcher
                    status · upgrade · feeds
```

Three channels, three owners, one report:

| Channel | Owner | Mechanism |
|---|---|---|
| Release-assets (static binaries, AppImages, vendor tarballs) | **Soar** + our `packages/` | `soar install/update/remove`, pointed at our repo |
| apt-native packages | **apt** | read-only report; `apt-get upgrade` exec'd, never re-derived |
| Third-party apt sources + keys (docker, chrome, dbeaver, …) | **pantry feeds** | declarative `.sources` + fingerprint-pinned keyring, from `feeds/` |

`pantry` is a **reporter and a thin dispatcher, never a resolver.** It joins the three in
one `status` and delegates each action to its owner. The day it starts modelling dpkg
state or re-resolving releases is the day it loses to apt and Soar in every edge case.

---

## 2. Architecture: nothing is built, nothing heavy runs locally

**We build nothing, anywhere.** Upstream ships the artifacts (static musl binaries,
AppImages, tarballs) already built for their architectures. We consume them.

- **Per-arch is a metadata property, not a build.** Each `packages/<name>/pkg.toml`
  declares `[host].supported` (e.g. `x86_64-linux`, `aarch64-linux`) and the per-arch
  source (`${arch}` in the URL or a per-host table). Soar reads the signed metadata,
  picks the artifact for the machine's arch, and downloads it. The workstation gets
  x86_64, the Pi gets aarch64 — same repo, no build.
- **Apps with no arm64 asset** (arduino-ide, pinta) are simply absent on the Pi — marked
  `supported = ["x86_64-linux"]`, reported as "not available here", never built for arm64.
- **All the "work" runs in GitHub Actions**, on both `ubuntu-24.04` and `ubuntu-24.04-arm`
  (free on public repos): resolve versions, hash, audit archives, and — critically —
  **run the arm64 binary in the arm64 job** to prove it works, so we do not even need the
  Pi to verify. The CI container refreshes versions and keys and opens PRs; it never
  compiles an app.
- **Locally, only consumption is allowed:** `soar install/update` (download + place),
  `pantry feeds apply` (write apt config), `apt-get upgrade`. There is no local build, no
  local hash/audit/verify step. Anything that *produces or verifies* runs in CI; anything
  that *installs to your machine* is inherently local (that is the point of a package
  manager).

---

## 3. The channel repo

> **Amendment (decision 0002, 2026-12-18):** the `pkg.toml` / `sbuild` tree below is
> superseded by the current stav format — `maintainers.stav`, `packages/<name>/package.stav`,
> `packages/<name>/<version>.pin.stav`, `interface/` — with `soar recipe …` as the tooling.
> The design (three channels, one repo, signed index) is unchanged.

One GitHub repo is the channel. It holds **facts**, never artifacts (artifacts stay on
upstream releases and GitHub Releases; 200 MB AppImages in git make every clone pull them
forever).

```
pantry/                        # delfin-flow/pantry (public) · local clone /development/pantry
├── packages/<name>/pkg.toml   # soar-format: identity, update strategy, per-arch source,
│   └── <name>-<version>.toml  #   resolved URL + BLAKE3/SHA-256 + size per host (CI-written)
├── feeds/<id>.toml            # apt source: uri, suites, components, archs,
│                              #   key fingerprint (trust anchor) + public key material
├── keys/                      # minisign public key (signs the soar index)
└── .github/workflows/         # one CI: resolve/hash/audit packages, refresh keys, open PRs
```

CI output:
- `packages/` → `sbuild resolve` (GitHub API authoritative for assets, Anitya for version
  hints) → `hashfill` → `audit` → signed `metadata-<arch>.sdb.zstd` → GitHub Releases.
  Soar consumes it via one `[[repositories]]` line (url + pubkey).
- `feeds/` → verify keys, check suite availability, and **propose** key-rotation PRs.

The one hard rule: **key rotation is a human-reviewed PR, never auto-merged.** A wrong
version bump fails CI; a wrong key change installs a backdoored feed.

---

## 4. The three tasks

1. **Adopt Soar; make the channel live.** Author `packages/` definitions for our tools
   (the ~8 soarpkgs lacks: fastfetch, neovim, deno, sourcegit, rpi-imager, arduino-ide,
   filezilla, freefilesync), wire CI to publish the signed index, migrate the four
   AppImages into Soar. *Done when:* `soar install <tool>` works from our repo on both
   archs, and the desktop entries / zsync deltas land.
2. **The feed utility + `feeds/` definitions.** Start as `pantry feeds audit` (read-only,
   no root, zero risk), grow the write path (`apply`/`remove`) with ownership-scoped
   `.sources` + keyring. Independent of Task 1.
3. **The dispatcher.** `pantry` as one command over the three: `status` (one report),
   `upgrade` (delegates to Soar + apt), `feeds`. Thin because Task 1 already gave the
   release-asset half for free.

Order: 1 first (proves the channel→CI→consume loop cheaply); 2 in parallel (it touches
nothing Soar touches); 3 last (glue). Before migrating the real machine in Task 1: one
live Soar cycle on a throwaway prefix (`install` / force an update failure → restore /
`remove` → only its own files gone), per `docs/bake-off.md` §5.

---

## 5. The one custom engine — feed manager

Everything else is adopted; this is the only code we own, because neither Soar (no apt by
design) nor metapac (its PR #234: "apt repos are not yet managed") covers it.

- `feeds/<id>.toml` declares `uri`, `suites`, `components`, `archs`, and the **key
  fingerprint** (the trust anchor) plus the public key material (committed — public keys
  are public, and pinning them beats re-fetching a URL vendors move).
- `apply` writes `/etc/apt/sources.list.d/pantry-<id>.sources` (deb822) +
  `/etc/apt/keyrings/pantry-<id>.asc`, scoped via `Signed-By` — never the global keyring.
- `remove` deletes only the two files pantry wrote, and **never claims to uninstall**
  dpkg packages installed from that feed (they stay; they just stop receiving updates).
- **Dual-key rotation window:** a rotation may list old + new fingerprints; if the vendor
  rotates first and the new one is not yet reviewed, `apt-get update` fails closed.
- A scoped key limits *which key authenticates* the feed — not what its packages do.
  Maintainer scripts still run as root; enabling a feed is a trust decision every time.

---

## 6. What's closed (adopted / dropped)

- **Release-asset engine → Soar + soarpkgs.** Passed the bake-off on every criterion,
  including rollback (backup/restore, `install@version`, `update --keep`) and
  ownership-aware removal, plus declarative `packages.toml` and profiles. See
  `docs/bake-off.md`.
- **Pantry profiles → WorkFlows / metapac.** WorkFlows owns *what the machine is*;
  metapac owns *which apt packages are present*; pantry owns *where a version comes from*.
- **`script` recipe kind → dropped.** Arbitrary shell is not a transactional install.
- **Our own channel/client/CI → dropped.** The soar-format repo is the channel; Soar is
  the client; `sbuild` in GitHub Actions is the CI.

---

## 7. Trust model (condensed)

Three claims, three different answers: **transport integrity** (bytes match the digest),
**channel integrity** (the digest came from the publisher — Soar's signed index, pantry's
committed fingerprints), **upstream provenance** (the bytes came from the project's build
— selectively, via GitHub asset digests/attestations when upstream provides them). A
GitHub release digest is a digest of uploaded bytes, not a vendor signature. minisign
signs the index when remote install authority exists — not "when strangers arrive", not
per-artifact.

---

## 8. Out of scope (deliberate, revisitable)

building any binary · apt/deb stream · artifact mirroring · custom delta protocol ·
daemon or tray app · brew/nix as install or version source · Flatpak/Snap/Homebrew/Nix ·
owning dpkg state · pantry profiles · the `script` recipe kind.

---

## 9. Still open

1. ~~**Repo name**~~ — **decided 2026-11-30: `pantry`** (channel repo + the CLI share it).
2. **Where the ~8 missing package definitions live** — our own soar repo (chosen: yes) vs
   upstream soarpkgs PRs.
3. ~~**Repo visibility**~~ — **decided 2026-11-30: public, on the `delfin-flow` GitHub org**
   (the arm64 runner is free only on public repos). Local clone at `/development/pantry`
   (all project repos live directly under `/development/`), remote
   `git@github.com:delfin-flow/pantry.git`. Registry entry goes in
   `/development/delfin-flow/projects/README.md` → *GitHub (delfin-flow org, public)* once
   the repo exists; pending, not yet written. The throwaway test does not create it.
4. **Feed scope** — keep the feed manager for the ~6 apt-only tools (docker, chrome,
   codelite, claude-desktop, charm, mx), or leave them manual.
5. ~~**Install layout**~~ — **decided 2026-11-30: Soar's default (`~/.local/share/soar`)**, no
   custom prefix; the four AppImages and the `/opt` trees (FileZilla, FreeFileSync) migrate
   one-by-one. The *verification* runs in a throwaway `/tmp` prefix so the default tree is
   not seeded by the test.
6. **The Pi** — which OS (Debian 13 arm64 / Raspberry Pi OS arm64) and headless or not;
   headless means no AppImage/desktop work to prove.

---

## 10. Relationship to existing work

| Piece | Role |
|---|---|
| **Soar** (pkgforge) | the package manager — release-assets, adopted |
| **soarpkgs** | the default repo — adopted; ours fills its gaps |
| **WorkFlows** | owns profiles / *what the machine is* |
| **metapac** | owns declarative apt package intent (`sync`, never blind `clean`) |
| **FreshPoint** | owns recovery from drift; pantry emits receipts, not a second backup |
| **pantry** | the dispatcher + the feed manager + the soar-format repo |

None of the six re-derives another's decisions. If metapac later adds apt repo/key
management, migrate feed ownership once, with a versioned transition — never two tools on
the same `.sources`/keyring paths.

---

Nothing in this document has been executed. Next action: Task 1 (adopt Soar, author
`packages/`, make the channel live), starting with the live Soar verification on a
throwaway prefix before touching the real machine.
