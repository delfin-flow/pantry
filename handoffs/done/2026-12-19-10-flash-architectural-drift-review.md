# Followup — fix open issues and audit pantry for architectural drift against the engineering + methodology workspaces

Status: done
Date: 2026-12-19
Model: flash
Agent/Skill: developer
Project: /development/pantry
Source session: project-manager (pantry, 2026-12-19)

This is a **followup** (session-resume artifact): the work of the previous sessions continues
from here. A fresh `pi-expert developer` session in `/development/pantry` sees nothing but this
note; read it whole before acting.

## Session line

- **Subject:** pantry (Rust CLI + channel repo) — repair the concrete issues found in status, then
  do a deep architectural / method-drift analysis against the internal workspaces.
- **Context:** pantry was built end-to-end (stories 01–09) with an assistant that did **not** have
  the engineering or methodology workspaces loaded. The design is sound and the roadmap is
  complete; the drift, if any, is against the *internal* guideline layer, not against pantry's
  own design docs.
- **State:** branch `main`, clean tree, `v0.3.6`, synced with `origin/main` (ahead 0).
  `handoffs/open/` was empty before this note; `handoffs/done/` holds notes 01–09.
  Roadmap: all 9 stories `done`. Decisions: `decisions/0001`, `0002` in `decisions/INDEX.md`.
  37 tests pass (`cargo test`); one compiler warning.
- **Decisions taken here:** none yet — the audit may produce new `decisions/0003-…` entries
  (the deferred `--json` output contract already anticipates one).
- **Continuation point:** this note, part A (fixes) then part B (drift audit).

## Constraints for this run

- **Low-bandwidth mode:** operate offline. No web, no fetches, no `cargo update`, no installs, no
  `git push` / network git commands. `cargo test` / `cargo clippy` offline against the vendored
  cache is fine (both work; `clippy 0.1.100` is installed).
- **No sudo.** Anything touching the real machine (`/etc/apt`, `/etc/apt/keyrings`) is an
  operator step — print the command, never run it. Anything on the real machine that alters files
  is backed up first and revertible.
- **Project non-negotiables** (`AGENTS.md`): pantry never resolves; no artifact in git;
  key rotation is a human-reviewed PR; feeds write only their own two files; no silent system
  changes.
- **Charter seals:** engineering/methodology charter sections (Role, Authority, Invariants,
  Decision Boundaries, Escalation) are **authored** — read and comply, do not edit them.
  Guidelines under `workspaces/engineering/*_guidelines.md` and `workspaces/methodology/` are
  derived zones; if a real defect in one is found, report it to the operator rather than
  silently rewriting.
- **Decisions precede broad edits:** if a drift fix changes a boundary or a contract, write the
  decision entry first, then the code.
- **Run ceiling:** ≤ 60 minutes; split into a second note rather than overrun. Report what was
  not done explicitly.

## Part A — fix the issues found in the status report

1. **Dead code — `HELP_UPGRADE` unused (compiler warning).**
   `src/main.rs:74` defines `HELP_UPGRADE` but nothing references it. The `v0.3.6` per-command
   help pass presumably left it unwired: check whether `pantry upgrade --help`/`-h` should print
   `HELP_UPGRADE` (the other subcommands print their long help) and wire it, rather than
   deleting the text. Verify with a test + `cargo clippy -- -D warnings` clean.
2. **Stale `README.md` "Current state".** It still says `v0.2.0` and predates stories 06–09
   (feeds registry, `feeds apply`/`remove`, `upgrade`, feeds batch 2). Refresh it in place
   (revise, never append) and keep the file ≤ 80 lines.
3. **Structure check — `docs/` has no `proposal.md`.** `docs/plan.md` is the design (closed form)
   and `docs/index.md` is the docs map. Decide against
   `/development/llm_profiles/workspaces/methodology/project_structure_guidelines.md` whether
   `plan.md` is pantry's proposal equivalent (then state it in `docs/index.md`/AGENTS.md) or a
   proposal is missing — do not create a second authority document that duplicates `plan.md`
   (see the documentation-drift note:
   `/development/llm_profiles/memory/notes/2026-10-23-documentation-drift-competing-authority-not-volume.md`).
4. **Commit grammar.** `git log` shows `fix:`, `style:`, `feat:`, `chore:` **without** story
   numbers, while `AGENTS.md` and the methodology convention ask for `feat (NN)` / `fix (NN)`.
   Do not rewrite history. Decide the forward rule (next story is 10) and, if warranted, correct
   the wording in `AGENTS.md` so the stated convention matches what the repo actually does.
5. **`roadmap/ROADMAP.md`:** add the open row for this note (story 10) and link
   `roadmap/followups/2026-12-19-cli-output.md`'s still-deferred items — keep the table the
   single source of the work order.

## Part B — deep architectural drift audit against the internal workspaces

Read (do not modify) and audit pantry against these, in this order:

- `/development/llm_profiles/workspaces/engineering/WORKSPACE.md` — Authority, Invariants 1–10,
  Decision Boundaries, Paradigms.
- `/development/llm_profiles/workspaces/engineering/rust_development_guidelines.md`
- `/development/llm_profiles/workspaces/engineering/cli_first_guidelines.md`
- `/development/llm_profiles/workspaces/engineering/technology_selection_guidelines.md`
- `/development/llm_profiles/workspaces/engineering/development_process_guidelines.md`
- `/development/llm_profiles/workspaces/engineering/package_management_guidelines.md`
- `/development/llm_profiles/workspaces/methodology/WORKSPACE.md`
- `/development/llm_profiles/workspaces/methodology/project_structure_guidelines.md`
- `/development/llm_profiles/workspaces/methodology/git_commit_conventions.md`
- `/development/llm_profiles/workspaces/methodology/icm_mwp_guidelines.md`
- `/development/llm_profiles/workspaces/methodology/software_development_style_guides.md`

Questions the audit must answer, each with evidence (file:line or command output) and a
verdict — *compliant / drift / justified deviation (with decision)*:

- **Determinism & offline-first (inv. 1–2):** does anything in `src/` depend on network, wall
  clock, unordered iteration, locale or host state beyond what `status`/`upgrade`/`feeds`
  legitimately read? Is the report output byte-stable for the same host state?
- **Type safety & parse-don't-validate (inv. 3, Paradigms):** how are the `.toml` feed defs,
  `.stav` packages, key fingerprints and CLI args parsed? Hand-rolled parsing without types,
  unchecked `unwrap`/`expect`/`panic!`/stringly-typed error paths?
- **Privacy / sovereignty (inv. 4–5):** zero third-party dependencies today (`Cargo.toml` has no
  `[dependencies]`, JSON handled without serde) — confirm nothing phones home and record the
  no-dependency stance as an explicit decision if it is deliberate (it affects the deferred
  `--json` work).
- **Testability & contract before implementation (inv. 6, 9):** the 37 tests — do they defend the
  **contracts** (CLI exit-code map, output streams, `.sources`/key file content, `Signed-By`
  scoping) rather than the implementation? Is there a contract doc for each surface
  (`docs/cli.md`, `docs/feeds.md`, `docs/upgrade.md`) and does the code match it? The deferred
  `--json` follow-up is an explicit inv.-9 case: contract/decision first.
- **Entry before machinery (inv. 10):** first-run `pantry status` / help / error paths deliver a
  win in one step and reveal machinery later?
- **Error handling & degradation** (style guides): explicit error types, exit-code map,
  degradation policy when `soar`/`apt` are absent — audited, or accidental?
- **Minimalism & dependency isolation (inv. 7–8):** zero deps, `Cargo.lock` committed, no global
  installs; CI workflow files (`.github/`) — do they pin toolchains and avoid unpinned downloads?
- **CLI-first conventions:** `--help` per subcommand, `--dry-run`, `--` separator, streams
  (stdout result / stderr status), single-instance/daemon split — is the surface consistent
  across `status`, `feeds`, `upgrade`?
- **Methodology conformance:** README/AGENTS/roadmap/docs shape; `docs/index.md` current;
  `decisions/INDEX.md` current and one line per entry; handoff notes journaled correctly (done
  notes with `## Result`, roadmap backlinks); `handoffs/open/` empty apart from this note.

## Deliverable

1. The Part A fixes committed on `main` (local only — no push; offline), tests passing,
   `cargo clippy -- -D warnings` clean.
2. The Part B audit written to a **durable project path** — `docs/architecture-review.md`
   (then indexed in `docs/index.md`), one finding per line/entry: severity, evidence, verdict,
   and the proposed fix or new decision number. Do **not** fix broad architectural items inside
   this run unless trivial and clearly in-scope — record them as roadmap/followup items so the
   next session picks them up.
3. Any new decisions as `decisions/NNNN-<slug>.md` + a line in `decisions/INDEX.md`.
4. Complete this note per the handoff protocol: `Status: done`, `## Result` (outcome + commit
   hashes / durable paths), `git mv` to `handoffs/done/`, roadmap row updated.
5. Report explicitly what was not done or could not be verified offline.

## Result

Story 10 delivered on `main` (local only — no push, offline/low-bandwidth).

**Part A fixes**
- `HELP_UPGRADE` wired: single constant in `src/main.rs:74`, printed by `src/upgrade.rs:158`;
  the existing `subcommand_help_is_ok` test covers `upgrade --help`.
  `cargo clippy --offline --all-targets -- -D warnings` clean (also fixed 5 test-only lints
  in `src/feeds.rs`); `cargo test --offline` 37 passed.
- README refreshed in place for `v0.3.6` (43 lines); AGENTS.md corrected (`package.stav` +
  `<version>.pin.stav` per decision 0002, proposal-equivalence pointer, commit grammar; 58
  lines).
- Proposal equivalence: `docs/plan.md` declared pantry's proposal equivalent in
  `docs/index.md` and AGENTS.md; §2–§3 carry the decision-0002 amendment pointer; no
  duplicate `proposal.md`.
- Commit grammar: decision 0004 (story deliveries `feat (NN)`/`fix (NN)` from 10; non-story
  changes unnumbered; handoff completion `handoff: <slug> done`).
- Roadmap: story 10 row added and flipped to done in this handoff commit; architecture
  follow-up file linked from Deferred.

**Part B audit**
- `docs/architecture-review.md` (indexed in `docs/index.md`): findings AR-01..AR-26, one per
  entry with severity, evidence, verdict, proposed fix/decision. Actionable gaps queued in
  `roadmap/followups/2026-12-19-architecture-review.md`.
- New decisions: `decisions/0003-zero-third-party-dependencies.md`,
  `decisions/0004-commit-grammar.md` (both indexed in `decisions/INDEX.md`).

**Durable outputs / commits**
- Work commit `b40c732` — `feat (10): status-report fixes + architectural drift audit
  (docs/architecture-review.md)`.
- This handoff commit — note moved to `handoffs/done/`, roadmap tick.

**Not done / could not verify offline**
- No `git push`; CI workflows read only, not executed (AR-21 is a static finding).
- No live `pantry` run against the workstation's `/etc/apt`; sample outputs not regenerated.
- Non-trivial audit findings left as roadmap/follow-up items per the note's scope (AR-11
  upgrade stdout leak, AR-10 binary tests, AR-21 CI pinning, AR-12/13/16/17/18/22/25 etc.).
- `--json`, `--quiet`, `--verbose` remain deferred in
  `roadmap/followups/2026-12-19-cli-output.md`.
