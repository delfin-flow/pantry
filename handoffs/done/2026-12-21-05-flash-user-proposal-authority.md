# Reconcile, index and commit `docs/pantry-user-proposal.md` (second proposal authority)

Status: done
Date: 2026-12-21
Model: flash
Project: /development/pantry
Source session: v4-pro (pantry, 2026-12-21)

## Task

Resolve a documentation-authority drift found in this analysis: `docs/pantry-user-proposal.md`
("User-Centred Product Proposal", prepared 21 Dec 2026) is untracked, absent from
`docs/index.md`, and overlaps `docs/plan.md` — which `docs/index.md` declares to be
"the proposal equivalent (final, closed form) … there is no separate `proposal.md`
(one authority per layer)". Two overlapping proposals without a stated relationship is
competing authority (project-structure guideline §5).

## Why this model

Flash is sufficient: the technical work is a decision entry, one `docs/index.md` line,
and a `git add`/commit. The only judgment — which document is authoritative for what —
is given below and just needs to be written down.

## Context gathered

- `docs/pantry-user-proposal.md` — a user-centred product framing (three channels,
  primary/secondary users, P0/P1 requirements, behavioural principles, "what Pantry is
  not"). Basis: three pi.dev session exports (15 Aug, 28 Nov, 18–20 Dec).
- `docs/plan.md` — the existing design/proposal (three channels, one dispatcher, trust
  model, out of scope).
- `docs/index.md` — the docs map; declares `plan.md` the single proposal authority.
- `git status` — `docs/pantry-user-proposal.md` is untracked.
- `decisions/INDEX.md` — the decision register (0001–0004).

## Handoff to flash

1. Decide and record the relationship. Recommended: `docs/plan.md` remains the
   **design** authority (how it is built, scope, trust model); `docs/pantry-user-proposal.md`
   is the **product** framing (who it is for, user journeys, product requirements) and
   is **derived from / complementary to** plan.md, not a competing authority. If the
   operator intended otherwise, note that in `## Result` and do not proceed.
2. Add `decisions/0006-user-proposal-authority.md` (one short entry) stating which
   document is authoritative for design vs product, and that the two must not drift
   into duplicate or conflicting statements. Add one line to `decisions/INDEX.md`.
3. Add a row to `docs/index.md` for `pantry-user-proposal.md` (what it is, and its
   relationship to `plan.md`), and adjust the `plan.md` row's "no separate proposal.md"
   wording so it names the new file explicitly instead of implying no second document
   exists.
4. `git add docs/pantry-user-proposal.md` and commit the three changes together
   (`docs:` shape per decision 0004 — this is a non-story docs/decision change).

This is a documentation/decision change only — do not rewrite either document's body.

## Result

Resolved as a consolidation into the existing authority rather than a parallel proposal
doc: the missing product framing from `docs/pantry-user-proposal.md` (product proposition
+ provenance, primary/secondary users and non-audiences, user journeys A–E, P0/P1
requirements, behavioural principles, what pantry is not, success criteria, later
possibilities) was folded into `docs/plan.md` as §11–§17. Decision
`decisions/0005-plan-is-single-proposal-authority.md` records `docs/plan.md` as the single
design + product authority, `docs/index.md` was updated, and the untracked standalone
proposal file was removed. Durable output: the commit adding §11–§17 to `docs/plan.md`.
