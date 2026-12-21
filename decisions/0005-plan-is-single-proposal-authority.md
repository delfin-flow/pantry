# 0005 — `docs/plan.md` is the single proposal authority; product framing folded in

- **Date:** 2026-12-21
- **Status:** current

## Decision

`docs/plan.md` is pantry's single design **and** product authority. The 2026-12-21
user-centred product proposal (`docs/pantry-user-proposal.md`, never committed) added
missing product framing — product proposition, primary/secondary users and non-audiences,
user journeys, P0/P1 requirements, behavioural principles, "what pantry is not", success
criteria, and later possibilities. That framing has been folded into `docs/plan.md`
§11–§17, and the standalone proposal file was removed rather than kept as a second
authority.

## Why

`docs/index.md` already declared `docs/plan.md` the proposal equivalent (one authority
per layer, project-structure guideline §5). Keeping a parallel proposal document created
competing authority and overlap. Folding the unique content into `plan.md` preserves the
information without forking the definition (engineering/methodology invariant: one
definition, one home).

## Consequences

- `docs/plan.md` §1–§10 remain the design; §11–§17 are the product framing.
- No separate `proposal.md` exists; the proposal is `plan.md`.
- `docs/pantry-user-proposal.md` is deleted; it was untracked, so no history is rewritten.
