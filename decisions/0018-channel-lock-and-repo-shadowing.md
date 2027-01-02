# 0018 — Channel lock applies to the installed copy; repo-vs-repo shadowing is reported

- **Date:** 2027-01-02
- **Status:** current · amends 0013 and 0015

## Decision

1. **The channel lock is an assertion about installed state, not a lookup filter.** With a
   locked Soar repository `[channel] pkg = "<repo>"`, a pin is satisfied only by an
   **installed copy of the desired version from that repository**. An installed copy of the
   desired version from another repository does not satisfy the pin and the lock is not
   bypassed. (The Soar-installed facts therefore carry the repository: `Facts` takes the
   installed `SoarItem`s, not bare version strings.)
2. **Repo-vs-repo shadowing is reported like apt-vs-Soar shadowing.** When the chosen
   source is a Soar repository *R* and another installed copy of the package comes from a
   different Soar repository (or from apt), it is reported as
   `shadowed: <source> <version> (remove manually: …)`. The chosen copy from the locked
   repo is `ok`; copies from other repos are the shadowed ones. Same-repo duplicates with a
   different version are a shadowed copy of the same source.
3. **Libraries are pinned/channelled/shadowed exactly like apps** (per 0016 — the decision
   is name-agnostic). The printed removal hint is the owning channel's own command
   (`apt-get remove <pkg>` for apt, `soar remove <pkg>` for Soar); pantry never removes.

## Why

Decision 0015 says a locked Soar repo has no fallback to other repos or apt. The review
(AR-30, TS-01) showed `Facts` discarded the installed item's repository, so an installed
copy of the desired version from any repo returned `Ok("soar")`, silently bypassing the
lock; and the company-profile conflict (host has `libfoo 1.0` from `soarpkgs`, profile pins
`libfoo 2.0` from `acme-work`) had no model.

## Consequences

- `Facts.soar_installed` is `&[SoarItem]` (name, repo, version); `decide` matches both
  version and repository for a locked pin, and the installed summary names the repository.
- `best_soar_item` uses a total tie-breaker (rank key, then repo name, then version) so
  equal-rank candidates never depend on tool output order (AR-29).
- `Shadow` carries the source repository when the shadow is a Soar copy.
- Tests cover the locked-repo-with-foreign-installed-copy case, repo-vs-repo shadowing, and
  a library package pin.
