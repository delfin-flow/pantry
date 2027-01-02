# 0020 — Commit grammar corrected: unnumbered `feat:` for non-story feature work

- **Date:** 2027-01-02
- **Status:** current · amends 0004

## Decision

- **Story delivery:** `feat (NN): <summary>` or `fix (NN): <summary>` with the roadmap story
  number.
- **Non-story change:** `fix:`, `feat:`, `style:`, `chore:`, `docs:` — an unnumbered `feat:`
  is allowed for feature work that is not a numbered roadmap story.
- **Handoff completion:** `handoff: <slug> done`.
- Post-story-10 work is tracked in `roadmap/ROADMAP.md` prose (the v0.4–v0.7 feature log)
  and the open handoffs are listed from the roadmap work queue, not from the story table.

## Why

Decision 0004 listed only `fix:`, `style:`, `chore:`, `docs:` for non-story changes, but
v0.4–v0.7 shipped as unnumbered `feat:` commits (audit, config, profiles, shadowing,
channel locks, `[audit] paths`) and one `refactor:`; the roadmap table stopped at story 10
(review AR-45). The grammar and the roadmap should describe the work that actually ships.

## Consequences

- `AGENTS.md` repo conventions list the corrected shapes.
- Future feature deliveries without a story number use `feat:`; the roadmap's story table is
  for stories, its prose log and work queue for everything else.
