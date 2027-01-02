# `pantry upgrade`

`pantry upgrade [--yes] [--dry-run]` is the dispatcher half of the CLI
(`docs/plan.md` §1, §4): it hands each channel action to its owner and never resolves versions
or re-derives package state.

| Channel | Owner | What `pantry upgrade` does |
|---|---|---|
| Release-assets | Soar | runs `soar update --no-color --no-progress` |
| apt-native | apt | runs `apt-get upgrade` (with `-y` when `--yes` is passed), prompting as apt normally does |
| pantry feeds | feed manager | read-only: prints the `pantry feeds audit` report; never applies a feed |

- `--yes` / `-y` passes `-y` to `apt-get upgrade`; without it apt handles its own confirmation
  prompt. Run against the real machine only when you intend the upgrades to happen.
- `--dry-run` prints the exact delegate commands and the feeds audit without running
  anything and without a network lookup (the self-update plan is pure).
- Missing owners (`soar` or `apt-get` not installed) are reported as skipped, not failures.
- A delegate that exits non-zero is reported in the summary and makes `pantry upgrade` exit 1.
- Enabling a feed stays explicit: `pantry feeds apply <id>` (see `docs/feeds.md`).
- `pantry`'s own binary is updated by replacing it with the latest GitHub release asset,
  except when it was installed with cargo (it lives under `$CARGO_INSTALL_ROOT/bin`,
  `$CARGO_HOME/bin` or `~/.cargo/bin`): then `upgrade` reports the binary as cargo-managed
  and prints `cargo install <crate> --locked --force` instead of overwriting it.

Sample dry-run output from the x86_64 workstation: `docs/upgrade-sample.txt`.
