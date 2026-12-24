# Follow-up — CLI output conventions pass (2026-12-19)

- **Status:** delivered in `v0.3.6`; the two deferred items below are **not** done and stay
  deferred until a consumer exists (confirmed 2026-12-24).
- **Trigger:** analysis of the pantry CLI against the CLI-output research
  (`/development/llm_profiles/workspaces/text/researches/cli-output-text-conventions/`).

## Delivered (v0.3.6)

- `SIGPIPE` reset — `pantry status | head -1` ends quietly (rc 141), no Rust panic.
- Self-check collapsed to one stderr line and skipped on usage errors/help/`feeds audit`.
- Mutator output (`feeds apply` live, `feeds remove` live, `upgrade` live) → stderr; reports
  (`status`, `feeds audit`, `--dry-run` plans) stay on stdout.
- Per-subcommand `--help`/`-h` (`status`, `feeds`, `feeds audit|apply|remove`, `upgrade`).
- Uniform `error:` / `hint:` grammar; unknown command no longer dumps the whole usage and gets
  a "did you mean" suggestion (edit distance ≤ 2).
- `feeds apply --dry-run` prints a `(dry-run)` marker line; `feeds remove --dry-run` drops the
  long `would run: rm -f …` line.
- `--` ends option parsing for `feeds apply/remove`; exit-code map (`0/1/2`) shown in `--help`.
- Contract documented in `docs/cli.md`.

## Deferred — not in this pass

### `--json` machine output for `status` and `feeds audit`

- **Why deferred:** no consumer exists (confirmed 2026-12-24) — and it is a new output
  contract, not a tweak: engineering invariant 9 (contract before implementation) says the
  schema is written before the code, via a decision entry for field names, framing (one JSON
  document vs JSON Lines), and stability promise. Reopen only when a consumer asks.
- **Scope when picked up:** `status --json`, `feeds audit --json` — one JSON document on
  stdout, no diagnostics/self-check lines on stdout (self-check already goes to stderr), same
  exit codes; zero-dependency JSON escaping (no serde in this crate); tests for both shapes;
  docs update.
- **Inputs needed:** the field names/shape (the natural source is the current text report),
  the framing choice, and whether the schema gets a version field.

### `--quiet` / `--verbose`

- **Why deferred:** not warranted by a present need (engineering invariant 7, minimalism);
  add only when a real consumer asks.
- **Scope if it becomes needed:** `-q/--quiet` suppresses non-essential status (never data,
  never errors), `-v/--verbose` adds operational detail, never debug dumps; semantics
  documented in `--help` and `docs/cli.md`.
