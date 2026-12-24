# Replace the soar JSON substring count with a bounded, zero-dep item scanner

Status: done
Date: 2026-12-21
Model: flash
Project: /development/pantry
Source session: v4-pro (pantry, 2026-12-21)

## Task

Fix the fragile JSON fallback in `src/status.rs` (`docs/architecture-review.md`
AR-04): `parse_soar_json_count` checks for `"items"` and counts occurrences of
`"installed_path"`, so a string value or nested object containing that literal would
over-count, and truncation/garbage is not detected. Replace it with a small
quote/escape-aware scan of the `items` array (still zero-dependency, per decision
0003), or — if the upstream `soar info --count` bug is now fixed — drop the fallback
entirely and record that.

## Why this model

Flash is sufficient: it is a single function plus tests in `src/status.rs`, bounded to
the one JSON shape `soar info --json` emits. The hard part is the spec below, not the
model.

## Context gathered

- `docs/architecture-review.md` — AR-04 (Medium, drift): `status.rs:321-326`.
- `src/status.rs` — `soar_installed_count_json` (runs `soar info --json …`) and
  `parse_soar_json_count` (the substring count). Called only when `soar info --count`
  fails (upstream soar v0.14.2 bug, noted in `docs/index.md`).
- `decisions/0003-zero-third-party-dependencies.md` — no serde; any scanner is
  hand-written and fail-closed.
- `docs/index.md` — records the upstream `soar info --count` nul-byte bug.

## Handoff to flash

1. First check (needs network) whether the upstream `soar info --count` bug is fixed in
   a current release. If it is, prefer deleting `parse_soar_json_count` and the
   `soar_installed_count_json` fallback, updating `docs/index.md` and the comment in
   `status.rs`. Record that in `## Result` and stop.
2. If the bug persists, implement a small scanner over the `"items"` value that:
   - confirms the top-level object has an `items` array (not just the substring),
   - walks the array counting object members whose key is exactly `installed_path`
     (string key, not a substring of any string value),
   - rejects truncation/unbalanced braces/quotes (returns `None`),
   - is ASCII-safe and quote/escape-aware for the strings soar emits.
3. Add tests: the current false-positive case (a string containing
   `"installed_path"` that must not be counted), truncation, garbage after `"items"`,
   and the existing happy/empty/error cases in `src/status.rs`.
4. Keep the fallback's caller behaviour unchanged (unavailable on scanner failure).

Tick AR-04 in `roadmap/followups/2026-12-19-architecture-review.md`. Run
`cargo test --offline` + `cargo clippy --offline --all-targets -- -D warnings`.

## Result

Done — upstream fixed the bug, so the fallback was dropped rather than replaced. Soar v0.15.0 (released 2026-12-21) includes commit `3c9a7b3` ("fix(db): count installed packages without a nul byte"), replacing the literal NUL in the SQL query with `char(0)`, so `soar info --count` works again. `parse_soar_json_count`, `soar_installed_count_json` and the JSON-fallback test were deleted from `src/status.rs`; `pantry status` now reads `soar info --count` directly and reports installed count as unavailable on failure (same failure behaviour, no fallback). `docs/index.md` records the resolution, `docs/architecture-review.md` marks AR-04 resolved, and `roadmap/followups/2026-12-19-architecture-review.md` ticks AR-04. `cargo test --offline` (45 unit + 10 CLI) and `cargo clippy --offline --all-targets -- -D warnings` pass.

Output location: `/development/pantry` — `src/status.rs`, `docs/index.md`,
`docs/architecture-review.md`, `roadmap/followups/2026-12-19-architecture-review.md`, and this
completed handoff note at `/development/pantry/handoffs/done/2026-12-21-04-flash-soar-json-count.md`.

Usage: 433359 tokens total; $0.025967
