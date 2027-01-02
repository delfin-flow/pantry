# Pantry — final design (post-bake-off)

Date: 2026-11-28 · Status: **design settled, repo bootstrapped 2026-12-18 (see `roadmap/ROADMAP.md`); package format in §2–§3 amended by decision 0002; product framing (§11–§17) folded in 2026-12-21 (decision 0005); profiles, shadowing, channel locks and library packages amended by decisions 0012–0016; `[audit] paths` by 0019** · This file and
`bake-off.md` (the Soar bake-off) live in `docs/`; the pre-pantry tooling (`apps.yml`, `apps-manage`) was removed 2027-01-02.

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

## 2. Architecture: installation never builds; packaging runs outside it

> **Amendment (decision 0007, 2026-12-24):** the "we build nothing anywhere" rule is
> relaxed — packaging and build steps are allowed **outside** the install (ad-hoc Docker or
> GitHub Actions, incl. aarch64; a self-built artifact lives as a release asset of its own
> packaging repo and is pinned like upstream). **Installation** still never builds: end
> users download a pinned artifact and use it. The per-arch metadata rule below stands
> where upstream ships artifacts.

Upstream ships the artifacts (static musl binaries, AppImages, tarballs) already built for
their architectures. We consume them; where it ships no pinnable artifact, a packaging
build outside the install fills the gap.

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
  Pi to verify. The CI container refreshes versions and keys and opens PRs; a packaging
  build (decision 0007) may run here too, never at install.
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
- **Pantry profiles → WorkFlows / metapac (superseded by decision 0012, 2026-12-27).**
  Pantry ships shared app/version profiles (`pantry profile …`, `[profile] active`,
  channel locks and shadow reporting). WorkFlows still owns machine profiles (*what the
  machine is*) and metapac *which apt packages are present*; pantry owns *where a version
  comes from*.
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

building any binary at install time (packaging builds outside the install allowed, decision
0007) · apt/deb stream · artifact mirroring · custom delta protocol ·
daemon or tray app · brew/nix as install or version source · Flatpak/Snap/Homebrew/Nix ·
owning dpkg state · the `script` recipe kind · dependency-tree resolution
(decisions 0011/0016 — individual library packages may be pinned, but pantry never resolves
dependencies). Pantry profiles are **in scope** since decision 0012 (§6).

---

## 9. Still open

1. ~~**Repo name**~~ — **decided 2026-11-30: `pantry`** (channel repo + the CLI share it).
2. ~~**Where the ~8 missing package definitions live**~~ — **resolved: our own soar repo**
   (`packages/`, signed metadata release; decision 0001/0002).
3. ~~**Repo visibility**~~ — **decided 2026-11-30: public, on the `delfin-flow` GitHub org**
   (the arm64 runner is free only on public repos). Local clone at `/development/pantry`
   (all project repos live directly under `/development/`), remote
   `git@github.com:delfin-flow/pantry.git`. Registry entry goes in
   `/development/delfin-flow/projects/README.md` → *GitHub (delfin-flow org, public)* once
   the repo exists; pending, not yet written. The throwaway test does not create it.
4. ~~**Feed scope**~~ — **resolved: the feed manager is kept** — 10 declared feeds live in
   `feeds/` (docker, chrome, edge, vscode, sublime-text, dbeaver, claude-desktop,
   cloudflared, charm, codelite).
5. ~~**Install layout**~~ — **decided 2026-11-30: Soar's default (`~/.local/share/soar`)**, no
   custom prefix; the four AppImages and the `/opt` trees (FileZilla, FreeFileSync) migrate
   one-by-one. The *verification* runs in a throwaway `/tmp` prefix so the default tree is
   not seeded by the test.
6. ~~**The Pi**~~ — **decided 2026-12-21 (decision 0006): Debian GNU/Linux 13 trixie on
   `rasptv`**, validated headless with the aarch64 release binary.

---

## 10. Relationship to existing work

| Piece | Role |
|---|---|
| **Soar** (pkgforge) | the package manager — release-assets, adopted |
| **soarpkgs** | the default repo — adopted; ours fills its gaps |
| **WorkFlows** | owns machine profiles / *what the machine is* (pantry owns app/version profiles, decision 0012) |
| **metapac** | owns declarative apt package intent (`sync`, never blind `clean`) |
| **FreshPoint** | owns recovery from drift; pantry emits receipts, not a second backup |
| **pantry** | the dispatcher + the feed manager + the soar-format repo |

None of the six re-derives another's decisions. If metapac later adds apt repo/key
management, migrate feed ownership once, with a versioned transition — never two tools on
the same `.sources`/keyring paths.

---

## Product framing (§11–§17)

Folded in from the 2026-12-21 user-centred product proposal (decision 0005). This file is
pantry's single proposal authority: the design is §1–§10, the product framing is §11–§17.

## 11. Product proposition

**Pantry is an open-source Linux software-maintenance companion for people who use
applications from a mixture of distribution repositories, vendor APT repositories and
standalone releases. It provides one clear view of update status, helps keep third-party
repositories and signing keys healthy, and delegates installation and upgrade work to the
package tools that already own it. Pantry is designed to make mixed-source Linux systems
easier to understand and safer to maintain — without replacing the user's existing package
managers.**

Provenance: synthesised from pi.dev session exports of 15 Aug 2026 (central application
inventory, AppImages), 28 Nov 2026 (narrowing to reporter/coordinator; profiles, scripts
and GUI ambitions reduced), and 18–20 Dec 2026 (three-channel model; feed audit, key
duplication, safe apply/remove, concise CLI output, paid-feed consent, architecture
support, APT hand-off).

Why it is beneficial: less fragmented maintenance; better visibility of third-party
sources; fewer avoidable update failures (duplicate sources, missing/mismatched keys
caught before they break `apt update`); safer, more deliberate changes (dry runs, scoped
feed changes, clear reversal, no automatic `apt update`); consistency across x86-64 and
ARM64 hardware; reuse of mature tools rather than reproducing their behaviour.

## 12. Who pantry is for

**Primary user:** a technically capable Linux desktop or workstation user who:

- runs a Debian-based system;
- installs some applications outside the distribution's standard repositories;
- wants to keep those applications current without manually remembering every source;
- is comfortable using a terminal but does not want verbose, cryptic output;
- values knowing exactly what a command will change;
- may use both an x86-64 computer and an ARM64 device such as a Raspberry Pi.

**Secondary users:** Linux enthusiasts and homelab users with a mixture of vendor
repositories and standalone applications; developers who use software from several
upstream vendors; technically responsible individuals maintaining a small number of
Debian-based machines.

**Not aimed at:** enterprise fleet management, beginner-friendly desktop app-store users,
or every Linux distribution.

## 13. User journeys

**A. Check what needs attention.** `pantry status` gives one concise overview answering:
is the release-based channel available and healthy; how many native APT packages are
upgradable; which updates are worth looking at now; are there Pantry-managed feed or
signing-key problems. Long lists are limited sensibly, with a clear indication that more
entries exist and a direct way to see them.

**B. Review third-party sources.** `pantry feeds audit` presents each feed as one compact,
readable line `[feed name] — [relevant feed details] · [repository URL]`, URL last, not
split across redundant headings or padded with implementation details. It identifies
material problems (missing/mismatched source or key; duplicate keys or duplicate
vendor/Pantry source definitions; a vendor-managed source conflicting with the
Pantry-managed one; a key/source situation Pantry cannot safely manage) and tells the user
what is wrong and what safe action is available. Pantry must not silently delete
vendor-owned files or guess which duplicate key to remove.

**C. Enable an application from a third-party APT repository.** The user previews the
change with a dry run. On apply, Pantry adds only the repository configuration and
signing-key material that Pantry owns; it does **not** run `apt update` automatically and
does **not** install the application as a side effect. It shows the next steps in ordinary
language (`sudo apt update`, `sudo apt install <package-name>`).

**D. Remove a Pantry-managed feed.** The action is scoped to Pantry's own repository
configuration and key material. It must not uninstall packages previously installed
from that feed, and the user gets a simple, memorable reversal command. Pantry does not
automatically remove a vendor's original source or key file; where a duplicate vendor
configuration needs attention, it explains the conflict and provides a specific, safe
remediation path for the user to approve.

**E. Maintain more than one architecture.** The same application works on x86-64 and ARM64
Linux systems. An application is available only where its upstream release provides a
compatible artifact; lack of an ARM64 build is reported as unavailability, not as a Pantry
failure.

## 14. Product requirements

### P0 — core experience

1. **Unified status.** One command summarises the supported release-based and native APT
   channels, including available updates.
2. **Coordinated upgrades.** The user initiates upgrades through the underlying manager
   responsible for each channel. Pantry must not reimplement dependency resolution.
3. **Third-party feed catalogue.** A curated set of supported vendor APT feeds, including
   the information needed to configure each source and verify its signing key.
4. **Feed audit.** A read-only report of the known feeds identifying missing, conflicting,
   duplicated or unhealthy source/key state.
5. **Feed apply and remove.** Add or remove Pantry-managed feed configuration without
   taking ownership of installed package state.
6. **Safe preview.** A dry run for system-changing actions, showing the proposed result
   before the user applies it.
7. **Explicit APT hand-off.** Applying a feed must not automatically run `apt update` or
   install a package; show the appropriate next command(s) instead.
8. **Paid-feed consent.** Free feeds are the default; a paid feed requires explicit user
   authorisation rather than being enabled accidentally.
9. **Key and source health.** Detect duplicate or inconsistent keys and source definitions;
   run a concise health check during normal use as well as offering the detailed audit.
10. **Architecture availability.** Pantry for x86-64 and ARM64 Linux; application-level
    architecture limitations reported accurately.

### P1 — trust, clarity and everyday usability

11. **Ownership-aware changes.** Pantry may remove only the files/configuration it owns; it
    must not silently overwrite or delete vendor-managed configuration.
12. **No hidden key material.** Do not print raw public-key content in ordinary output;
    show a clear trust/health result and only the detail needed to diagnose a real issue.
13. **Actionable warnings.** A warning identifies the affected feed and the relevant
    source/file where useful, then tells the user what they can do next; no walls of
    technical detail.
14. **Concise output.** Keep status and audit output focused on what Pantry manages and
    what the user needs to decide; do not clutter the normal status report with unrelated
    unmanaged repositories or incidental system facts.
15. **Consistent commands and help.** Every command has useful help, predictable errors and
    clear examples; piping or capturing output must not crash or expose a noisy
    diagnostic backtrace.
16. **Clear dry-run presentation.** A dry run is recognisable as a preview, without
    unnecessary reassurance text.
17. **Useful separation of information and action.** Reports stay easy to capture or pipe
    into other tools; action messages do not contaminate report output.

### Later possibilities, not core requirements

Machine-readable JSON output for status and feed audit · quiet and verbose output modes
(once a real use case justifies them) · a graphical interface · broader machine or fleet
management. These were considered but are not part of the current product promise; adding
them prematurely would make Pantry harder to explain and maintain. (JSON and quiet/verbose
are tracked in `roadmap/followups/2026-12-19-cli-output.md`; shared app/version profiles
shipped under decision 0012 and are part of the CLI.)

## 15. Behavioural principles

- **Delegate, do not replace.** Use the package manager that already owns the relevant
  software.
- **Make changes visible.** The user understands what will be added, changed or removed
  before applying it.
- **Keep the user's control.** Do not refresh APT indexes or install packages as an
  unexpected side effect of adding a feed.
- **Protect source ownership.** Do not delete another tool's or a vendor's configuration
  automatically.
- **Treat signing-key changes seriously.** A key change is a trust decision, not an
  ordinary version update.
- **Be concise, not cryptic.** Show enough context to act safely, without dumping internal
  paths, raw keys or unrelated system state.
- **Be honest about support.** An application without a compatible artifact for the
  current architecture is unavailable on that machine; Pantry does not imply otherwise.

## 16. What pantry is not

- a replacement for APT, dpkg or Soar;
- a new general-purpose package resolver;
- a universal Linux app store;
- a system for building or mirroring every upstream application's binaries;
- an automatic installer that silently changes APT sources and installs software;
- a tool that manages every APT source present on a machine by default;
- a full workstation-profile or operating-system reproducibility system;
- a fleet-management platform;
- a GUI application at its current stage.

## 17. Success criteria

Pantry succeeds when a user can:

1. Run one status command and understand what software needs attention without mentally
   combining several reports.
2. Audit the third-party sources Pantry manages and quickly recognise any real problem.
3. Add a supported vendor source without manually copying key-management instructions from
   a vendor website.
4. Understand exactly what happens when a feed is applied or removed.
5. Keep control of APT refreshes and package installations.
6. Trust that Pantry will not silently remove vendor configuration or package state.
7. Use the same familiar experience on supported x86-64 and ARM64 Linux machines.

The practical success test: the user can complete these tasks repeatedly without needing
to remember Pantry's internal design or consult its source code.

---

Implementation status lives in `roadmap/ROADMAP.md` (stories 01–10 delivered); this
document is the design and product contract, not a progress log.
