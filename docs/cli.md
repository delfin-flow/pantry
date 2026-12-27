# CLI contract — streams, exit codes, errors, help

The house rules pantry follows for its user-facing text (distilled from the CLI-output
conventions research in the text workspace; applied here).

- **stdout is the result, stderr is the status.** Reporters (`status`, `feeds audit`,
  and the `--dry-run` plans) write their report to stdout. A live mutation (`feeds apply`,
  `feeds remove`, `upgrade`) writes its progress and completion to stderr. A closed stdout
  pipe ends the process quietly (no panic/backtrace).
- **Exit codes:** `0` ok · `1` operation failed · `2` usage error. Never `126`/`127`.
  The `feeds` section of `status` is best-effort: a broken feed registry is reported as
  `definitions: unavailable (…)` but never changes the exit code (feeds is the least-critical
  channel); a broken Soar/apt section does.
- **Errors:** usage errors follow one grammar on stderr: `error: <what failed>`, an optional
  `hint: <next step>` when there is a recovery, then `usage: <line>`. No trailing full stop.
  Unknown command → `error: unknown command '<x>'` + `hint: did you mean '<y>'?` (within edit
  distance 2) + `hint: run 'pantry --help' for the commands` + `usage: …`.
- **Help:** `--help`/`-h` at the root and on every subcommand (`status`, `feeds`, `feeds
  audit|apply|remove`, `upgrade`, `setup`), accepted in any position before `--`; `--version`/`-V`
  prints `pantry <version>`; both exit 0, side-effect free, and suppress the self-check line.
- **Dry-run:** a `--dry-run` run is genuinely side-effect free, starts with
  `pantry <cmd> (dry-run)`, and prints the plan plus the `next:` steps. It never runs apt.
- **Setup:** `pantry setup [--dry-run] [--bin-dir <dir>]` puts `~/.local/share/soar/bin`
  (and, with `--bin-dir`, the pantry binary directory — what `install.sh` passes) on `PATH`
  by appending one guarded, marked block to `~/.profile` per directory (idempotent: a block
  already there is left alone; each marker lets `install.sh --uninstall` delete its block).
  `pantry status` reports the binary dir and the soar bin dir under `Setup`, and the
  self-check line warns while the soar dir exists off `PATH`.
- **Self-update:** `pantry upgrade` also checks the latest release of `pantry` itself
  (`releases/latest` redirect through `curl`), verifies the asset's sha256 in-process and
  replaces its own binary atomically; the dry-run reports the available version without
  downloading it. `install.sh --uninstall` is the removal channel.
- **Interactive:** no prompts, never reads stdin, never blocks. `--yes`/`-y` only affects
  `apt-get upgrade -y`; paid feeds need an explicit `--allow-paid`.
- **Options:** `--kebab-case`; `--` ends option parsing for every command and action.
- **Text:** ASCII only, no colour/ANSI, no icons; one record per line; anomalies only
  (anomaly suffix on the line, healthy lines carry none); exact counts
  (`… 124 more (run `apt list --upgradable`)`); no filler or re-assurance lines.

Not implemented (follow-up): `--json` machine output for `status`/`feeds audit`, and
`--quiet`/`--verbose` — see `roadmap/followups/2026-12-19-cli-output.md`.
