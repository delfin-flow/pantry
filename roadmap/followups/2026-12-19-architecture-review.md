# Follow-up — architecture review items (2026-12-19)

- **Status:** open queue — the detail and evidence live in `docs/architecture-review.md`
  (one finding per `AR-NN` entry); this file is the work order.
- **Trigger:** story 10 architectural drift audit against the engineering + methodology
  workspaces. Fixed in story 10: `HELP_UPGRADE` wiring/clippy clean, README/AGENTS/docs
  refresh, proposal-equivalence decision, std-only decision (0003), commit grammar
  (decision 0004), roadmap row.

## Done (follow-up pass)

- [x] **AR-11 (Medium)** — fixed: `feeds::audit_report()` + `upgrade::emit_feeds_audit`;
  live upgrade writes the feeds audit to stderr, dry-run to stdout; unit + binary tests.
- [x] **AR-10 (Medium)** — fixed: `tests/cli.rs` added — 7 binary/E2E contract tests
  (help/version clean streams, usage-error exit 2, feeds audit stdout + self-check
  exemption, dry-run apply/remove side-effect freedom, `--`, upgrade dry-run/live stream
  separation).

## Queued — pick in this order

1. **AR-21 (Medium)** — pin CI inputs: soar release/commit + SHA-256 verification
   (`metadata.yaml`), `rust-toolchain.toml`, actions pinned by commit SHA. Requires network
   at CI/PR time; not done offline.
2. **AR-12 / AR-13 (Low)** — settle and apply one error grammar (`error:`, `hint:`, `usage:`
   for usage errors) and one exit-code rule for bad feed ids (`feeds apply` vs `remove`).
3. **AR-22 (Low)** — make `--` and `--help` handling consistent across subcommands (or scope
   `docs/cli.md` to the supported positions).
4. **AR-16 / AR-17 / AR-18 (Low)** — `feeds apply` partial-write rollback; `feeds audit`
   exit code on definitions failure vs its "exit 0 always" doc; shell-quote printed
   revert paths.
5. **AR-04 / AR-06 / AR-08 (Low)** — soar JSON fallback real scanner (zero-dep per
   decision 0003); remove parser `unwrap()`; strict base64 validation in `pgp.rs`.
6. **AR-01 / AR-02 / AR-05 (Low)** — pin locale for `soar`, sort status lists (or document
   inherited order), typed error enum if parsers grow.
7. **AR-25 (Low)** — record the Pi target OS as Debian 13 trixie arm64 in a new decision
   (decision 0001's "Raspberry Pi OS arm64" line is stale).

## Not in this queue

- `--json` / `--quiet` / `--verbose` — tracked in
  `roadmap/followups/2026-12-19-cli-output.md`.
