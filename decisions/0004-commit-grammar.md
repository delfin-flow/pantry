# 0004 — Commit grammar: story numbers only on story deliveries

**Date:** 2026-12-19 · **Status:** current

## Decision

- **Story delivery:** `feat (NN): <summary>` or `fix (NN): <summary>`, where `NN` is the
  roadmap story number (next story is 10).
- **Not a story delivery:** the commit carries no number — `fix:`, `style:`, `chore:`,
  `docs:`.
- **Handoff completion:** `handoff: <slug> done` (the work commits first, then the note
  move to `handoffs/done/` + roadmap tick, as in handoff 09's commit rule).

## Why

`AGENTS.md` and the methodology convention ask for `feat (NN)` / `fix (NN)`, but history
since `v0.2.x` uses unnumbered `fix:` / `style:` / `feat:` / `chore:` / `docs:` for
post-story polish (for example the `v0.3.1`–`v0.3.6` CLI-output and audit passes, which
were not roadmap stories). Numbering belongs to story deliveries; non-story changes should
not invent a number. History is not rewritten; the convention is corrected in `AGENTS.md`.

## Consequences

- `AGENTS.md` Repo conventions now states the corrected rule.
- Story 10 (the architectural drift review) and later story deliveries use `(10)` onward.
- Work without a story number stays a plain `fix:` / `style:` / `chore:` / `docs:` commit.
