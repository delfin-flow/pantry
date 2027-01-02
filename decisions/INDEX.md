# pantry — decisions

pantry's own decision record. One decision per entry; the register is the load surface — read
the line, open the entry only when it matters.

| # | Date | Decision | Status |
|---|---|---|---|
| 0001 | 2026-12-18 | Bootstrap decisions (name, public org repo, BSD-3, Soar adoption, Rust CLI, feeds policy, scope) | current |
| 0002 | 2026-12-18 | Package format is the current stav one (`package.stav` + `<version>.pin.stav`, `soar recipe …`) — corrects `docs/plan.md` §3 | current |
| 0003 | 2026-12-19 | Zero third-party dependencies — Rust std only; bounded hand-written parsers, fail closed; applies to the deferred `--json` output | current (parsers clarified by 0021) |
| 0004 | 2026-12-19 | Commit grammar — story deliveries `feat (NN)`/`fix (NN)`, non-story `fix:`/`style:`/`chore:`/`docs:`, handoff `handoff: <slug> done` | current (amended by 0020: unnumbered `feat:` allowed) |
| 0005 | 2026-12-21 | `docs/plan.md` is the single design + product authority; product framing folded into §11–§17, standalone `pantry-user-proposal.md` removed | current |
| 0006 | 2026-12-21 | Pi/aarch64 validation target is Debian GNU/Linux 13 trixie on `rasptv` — supersedes decision 0001's Raspberry Pi OS arm64 line | current |
| 0007 | 2026-12-24 | Installation never builds; packaging/builds are allowed outside the install (ad-hoc Docker or GitHub Actions, incl. arm64; self-built artifacts as release assets of their own packaging repo) | current |
| 0008 | 2026-12-27 | pantry lifecycle — `install.sh` installs/uninstalls (with `pantry setup --bin-dir`), `pantry upgrade` self-updates from the latest release (curl + in-process sha256) | current (partially superseded by 0009: `pantry setup` removed) |
| 0009 | 2026-12-27 | installer owns the PATH blocks and the soar dependency notice; `pantry setup` removed (supersedes that part of 0008) | current |
| 0010 | 2026-12-27 | `pantry audit` — read-only offline survey of unmanaged software; suggestions via `soar query` (migration command or request issue link); hand-edited `~/.config/pantry/config.toml` (`[audit] ignore`, `[pin]`); installer runs it last | current (amended by 0019: default scan dirs + `[audit] paths`) |
| 0011 | 2026-12-27 | **pantry manages end apps/tools only — never libraries or dependency trees** (no dependency graph, no transitive resolution, no library lockfile) | current (partially superseded by 0016: individual library packages may be pinned; no dependency trees stays) |
| 0012 | 2026-12-27 | Profiles — shared app/version policies (`~/.config/pantry/profiles/` or channel-installed `share/pantry/profiles/`; signing = the channel's own); precedence later-wins: profile channels > other soar repos > pantry > apt; `pantry profile list|show|test|apply`; host config `[profile] active` | current |
| 0013 | 2026-12-27 | A profile pin's version shadows other installed copies — apt vs Soar conflict reported (`shadowed: … remove manually: …`), never removed by pantry | current |
| 0014 | 2026-12-27 | `pantry audit` checks the effective pinned versions (profiles + host config) and reports drift; host `[pin]` outranks profiles and overlaps are reported (`note: host config overrides profile …`) | current |
| 0015 | 2027-01-01 | Per-package channel lock `[channel] pkg = "<repo>"` (or `"apt"`) in host config and profiles — no fallback to other repos/apt; host config overrides profiles, overlaps reported | current |
| 0016 | 2027-01-01 | Libraries may be pinned/channelled/shadowed as individual packages; the hard boundary stays **no dependency-tree resolution** (supersedes the "never libraries" part of 0011) | current |
| 0017 | 2027-01-02 | Mandatory JigsawFlow application shape adopted (`contracts/` · `facades/` · `domain/` · `components/` · `commands/`, wired in `registry.rs` + `boot.rs`); registry hand-rolled over std (decision 0003 stands) | current |
| 0018 | 2027-01-02 | Channel lock is an assertion about the installed copy (a copy from another repo does not satisfy it); repo-vs-repo shadowing reported; libraries pinned/shadowed like apps | current · amends 0013, 0015 |
| 0019 | 2027-01-02 | `pantry audit` default scan dirs + `[audit] paths` recorded as the contract | current · amends 0010 |
| 0020 | 2027-01-02 | Commit grammar corrected: unnumbered `feat:` allowed for non-story feature work; roadmap prose tracks post-story-10 work | current · amends 0004 |
| 0021 | 2027-01-02 | Parsers one home: shared bounded TOML parser (`domain/toml.rs`) and fail-closed JSON reader (`domain/json.rs`) | current · clarifies 0003 |
| 0022 | 2027-01-02 | Profile discovery layout (Soar default root), duplicate installed ids + revision shadow reported, `profile test` asserts required channels, library pin/shadow semantics | current |
| 0023 | 2027-01-02 | CI build-tool apt packages stay unpinned — recorded deviation (trust anchors are pinned: actions, toolchain, soar archive, binaries, minisign) | current |
