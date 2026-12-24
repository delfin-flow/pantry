# 0007 — Installation never builds; packaging/builds are allowed outside it

- **Date:** 2026-12-24
- **Status:** current

## Decision

End-user installation **never builds**: soar/pantry download a pinned artifact and use it.
Packaging and build work is allowed **outside** the install — ad-hoc in Docker (runnable
on any machine, regularly and automatically) or in the GitHub Actions pipeline (including
`ubuntu-24.04-arm`, so aarch64 builds stay consistent). A self-built artifact lives in its
own GitHub repo as a release asset (e.g. an AppImage packaging repo following the
`ivan-hc/FileZilla-appimage` pattern), pinned by URL + hashes like any upstream artifact.

## Why

Some tools ship no pinnable plain-archive artifact (FileZilla's expiring signed URL,
FreeFileSync's self-extracting `.run`). The channel should cover them without pushing any
build work onto the user's machine, and the pipeline path moves the computational
overhead off the workstation.

## Consequences

- Supersedes the "nothing is built anywhere" wording: `AGENTS.md` non-negotiable,
  `docs/plan.md` §2 and §8 (out of scope "building any binary"), ROADMAP out of scope.
- The rest of §2 stands: per-arch is still a metadata property where upstream ships
  artifacts; installs verify hashes from the signed index; no artifact in git.
- Self-built artifacts are hosted on the packaging repo's GitHub Releases (never in git)
  and pinned in `packages/<name>/<version>.pin.stav` like any other artifact.
