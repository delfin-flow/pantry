# 0016 — libraries may be pinned/managed as individual packages; no dependency-tree resolution

- **Date:** 2027-01-01
- **Status:** current

## Decision

Supersedes the "never libraries" part of decision 0011. **pantry may pin, lock and shadow
individual library packages exactly like end apps and tools.** A company profile/channel can
carry a library version and shadow the distribution's default — via a Soar channel package
or a company apt feed — using the existing `[pin]` / `[channel]` / profile / shadow
mechanics; pantry does not care whether a package is an app, a tool or a library.

What remains a hard boundary (unchanged from 0011): **pantry never resolves dependency
trees** — no dependency graph, no transitive resolution, no dependency lockfile, no
`depends` handling. Each pinned package is a single item; its own runtime dependencies are
the owning channel's business (apt resolves; a Soar package bundles what it needs or is
self-contained). A profile that pins a library pins every item it wants, individually, and
the channel carries them; pantry checks/delegates each pin on its own.

## Why

Company dev profiles often need to shadow a distribution library version. The generic pin +
shadow model already handles it — the ban was over-broad. The real invariant is "no
dependency solving", not "no library names".

## Consequences

- Decision 0011 stands for dependency trees (no resolution, no graph, no lockfile).
- No functional change required: `evaluate()`/`decide()`/shadow already treat package names
  uniformly. Example: `[pin] libfoo = "2.0"` with `[channel] libfoo = "acme-work"`; apt's
  installed 1.0 is reported `shadowed: apt 1.0 (remove manually: sudo apt-get remove libfoo)`;
  a library that only exists in an apt feed is delegated as `sudo apt-get install libfoo=2.0`
  (apt resolves its own dependencies).
- Docs wording updated: AGENTS.md, README, `docs/plan.md` §8, profile docs/comment.
