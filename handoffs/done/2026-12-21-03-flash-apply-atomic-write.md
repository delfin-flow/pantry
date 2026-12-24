# Make `feeds apply` write atomically (temp + rename) so a partial write cannot stick

Status: done
Date: 2026-12-21
Model: flash
Project: /development/pantry
Source session: v4-pro (pantry, 2026-12-21)

## Task

Fix the partial-write gap in `pantry feeds apply` (`docs/architecture-review.md`
AR-16): the key file is written first, then the sources file; if the second write
fails, the key stays on disk with no source file and no automatic restore. Write both
files via temp + rename (or restore on failure) so a failed apply leaves the previous
state intact.

## Why this model

Flash is sufficient: the change is confined to `src/feeds.rs` `write_managed` /
`apply`, with a clear failure-path test to add. This is the only write-path fix, so it
gets its own note rather than riding the small-fix batch.

## Context gathered

- `docs/architecture-review.md` — AR-16 (Low, drift): `feeds.rs:1086-1101` — backup,
  then write key, then write sources; a second-write failure orphans the key.
- `src/feeds.rs` — `write_managed` (single `fs::write`), `apply` (the two writes),
  `backup_files` / `backup_root`.
- `docs/feeds.md` — apply semantics: scoped, backed up, revertible.
- `tests/cli.rs` — currently tests dry-run side-effect freedom only (live write needs
  root, so it is exercised via the unit tests in `src/feeds.rs`).

## Handoff to flash

1. Change `write_managed` to write to a temp file in the same directory
   (`<target>.tmp` or similar) and `fs::rename` it into place, so a single file is
   never observed half-written. Keep the permission set (0644) applied to the final
   file, and clean up the temp file on failure.
2. Make the two-file sequence in `apply` coherent: either write both to temp and rename
   both only after both temp writes succeed, or on the second rename/write failure
   remove the already-written file (restoring from the backup) and report it. State in
   the error message that the previous state was restored (or that a backup exists and
   where).
3. Add a unit test that exercises the failure path (e.g. a target directory that cannot
   be written for the second file, or a stubbed failing rename) and asserts no partial
   state remains and the error names the restore/backup.
4. Update `docs/feeds.md` if the visible behaviour (error wording) changes.

Tick AR-16 in `roadmap/followups/2026-12-19-architecture-review.md` when done. Run
`cargo test --offline` + `cargo clippy --offline --all-targets -- -D warnings`.

## Result

Done. `feeds apply` now stages both managed files as 0644 temp files in their target
directories and renames them into place; if the second rename fails the first is restored
from the backup (or removed when it did not exist before), errors state `previous state
restored` / `no files were changed` and name the backup manifest, and temp files are cleaned
up on failure. Three failure-path unit tests added, `docs/feeds.md` updated, and AR-16 ticked
in `roadmap/followups/2026-12-19-architecture-review.md`. `cargo test --offline` (46 unit +
10 CLI) and `cargo clippy --offline --all-targets -- -D warnings` pass.

Output location: `/development/pantry` — `src/feeds.rs`, `docs/feeds.md`,
`roadmap/followups/2026-12-19-architecture-review.md`, and this completed handoff note.

Usage: 689974 tokens total; $0.033503
