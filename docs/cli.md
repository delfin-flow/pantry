# CLI contract — streams, exit codes, errors, help

The house rules pantry follows for its user-facing text (distilled from the CLI-output
conventions research in the text workspace; applied here).

- **stdout is the result, stderr is the status.** Reporters (`status`, `feeds audit`,
  `config test`, and the `--dry-run` plans) write their report to stdout. A live mutation
  (`feeds apply`, `feeds remove`, `config fresh`, `config open` when it creates the file,
  `upgrade`) writes its progress and completion to stderr. A closed stdout pipe ends the
  process quietly (no panic/backtrace).
- **Exit codes:** `0` ok · `1` operation failed · `2` usage error. Never `126`/`127`.
  The `feeds` section of `status` is best-effort: a broken feed registry is reported as
  `definitions: unavailable (…)` but never changes the exit code (feeds is the least-critical
  channel); a broken Soar/apt section does.
- **Errors:** usage errors follow one grammar on stderr: `error: <what failed>`, an optional
  `hint: <next step>` when there is a recovery, then `usage: <line>`. No trailing full stop.
  Unknown command → `error: unknown command '<x>'` + `hint: did you mean '<y>'?` (within edit
  distance 2) + `hint: run 'pantry --help' for the commands` + `usage: …`.
- **Help:** `--help`/`-h` at the root and on every subcommand (`status`, `feeds`, `feeds
  audit|apply|remove`, `upgrade`, `audit`, `config`, `profile`), accepted in any position
  before `--`; the bare word `help` is an alias only in the command/action slot (never a
  flag, so `pantry profile show help` is the profile id `help`). `--version`/`-V` prints
  `pantry <version>`; both exit 0, side-effect free, and suppress the self-check line.
- **Dry-run:** a `--dry-run` run is genuinely side-effect free, starts with
  `pantry <cmd> (dry-run)`, and prints the plan plus the `next:` steps. It never runs apt.
- **PATH reporting:** `pantry status` shows the binary's directory and the Soar package bin
  dir under `Setup`, and the self-check line warns while `~/.local/share/soar/bin` exists
  off `PATH` (hint: re-run the pantry installer). The PATH blocks themselves are written by
  `install.sh` (decision 0009) into the login shell's rc file (`~/.profile` for bash/sh,
  `~/.zshrc` for zsh); pantry never edits shell rc files itself.
- **Audit:** `pantry audit [--verbose]` — the read-only host survey: software no channel
  manages, grouped by kind (AppImages, /opt, desktop entries, unmanaged executables in the standard Debian dirs — `~/.local/bin`, `~/.local/sbin`, `~/bin`, `/usr/local/bin`, `/usr/local/sbin` — plus any extra dirs from `[audit] paths = [...]`, `~` expanded to `$HOME`), each
  line a migration command (`available: soar install <pkg>`, honouring `[pin]`) or a request
  link; unmanaged apt sources point at `pantry feeds audit`; flatpak/snap are reported as
  not supported. No network and no root: availability comes from Soar's local index
  (`soar query`, skipped with a note when soar is not on PATH), dpkg ownership from
  `dpkg-query`. Hand-edited `~/.config/pantry/config.toml`
  (`$XDG_CONFIG_HOME/pantry/config.toml`) holds `[audit] ignore = [...]` (paths or bare
  names), `[audit] paths = [...]` (extra scan dirs), `[pin] <package> = "<version>"` (printed as `soar install <pkg>@<version>` when
  the channel has it, otherwise reported missing) and `[channel] <package> = "<repo>"` (lock
  the package to one Soar repository, or `apt`; a locked Soar repo has no fallback — other
  repos and apt are ignored for that package). `--verbose` adds candidates tried,
  matched package/versions/repos, the wrong-match issue link and the full request URL.
  `install.sh` runs it as its last step. When pins are configured (active profiles and/or
  host `[pin]`) the report also has a `Pinned versions (N)` section: each pinned app's
  installed state, the migration command (or unavailable reason) and any shadowed copy —
  plus `note: host config overrides profile '<id>' pin …` lines when the host config
  replaces a profile pin with another version.
- **Profiles:** `pantry profile list | show <id> | test <id> | apply <id> [--dry-run]` —
  shared TOML policy files (`[pin]`, `[channel]`, `[channels] soar/feeds`, `[audit] ignore`,
  optional `version`) discovered in `~/.config/pantry/profiles/` and in channel-installed packages
  (`<installed_path>/share/pantry/profiles/` as reported by `soar info -j`; Soar's
  default `~/.local/share/soar/packages` is the fallback — the channel's signed metadata
  is the signature). Active selection: host config
  `[profile] active = [...]`, later entries win; host `[pin]`/`[channel]`/`[audit] ignore`
  win over every profile. Precedence: profile channels (later wins) > other Soar repos
  (later wins) > `pantry` default channel > apt. A channel lock is an assertion about the
  installed copy: an installed copy from another repository does not satisfy it and is
  reported as `shadowed: soar <version> (<repo>) (remove manually: soar remove <pkg>)`;
  shadow reporting is name-agnostic (library packages follow the same rules).
  `profile test <id>` checks the required channels and exits 1 when one is missing;
  `profile apply` exits 1 when a live run leaves manual/unavailable entries or a delegate
  fails. Duplicate installed profile ids and a local profile shadowing a different
  installed revision are reported as `conflict:` / `note:` lines.
  `apply` prints a plan and delegates Soar installs (`soar install <pkg>@<version>:<repo>`);
  apt is printed as a manual `sudo apt-get install <pkg>=<version>`. The profile's version
  wins over any other installed copy: a conflicting copy is reported as
  `shadowed: apt <version> (remove manually: sudo apt-get remove <pkg>)` (or the Soar copy
  when apt is the source) — pantry reports, never removes. `status` shows the active
  profile's pin states; `audit` uses the effective ignore/pin policy. Host `[pin]` outranks
  profiles and every overlap (different version) is reported as a `note:` line in
  `status`, `audit`, `profile show` and `profile apply`.
- **Config commands:** `pantry config test` validates `~/.config/pantry/config.toml` and
  prints the path + counts; `pantry config fresh [--force]` writes the example config
  (refuses an existing file unless `--force`, which keeps the old file at a non-clobbering
  backup name — `config.toml.bak`, then `.bak.1`, `.bak.2`, …; the write notice goes to
  stderr); `pantry config open` opens it in `$VISUAL`/`$EDITOR` (or `xdg-open`, else
  prints the path), creating the example when missing (the create notice goes to stderr).
  A malformed config makes `pantry audit` fail with a hint pointing at `pantry config
  test` / `fresh`.
- **Self-update:** `pantry upgrade` also checks the latest release of `pantry` itself
  (`releases/latest` redirect through `curl`), verifies the asset's sha256 in-process and
  replaces its own binary atomically; the dry-run is a pure plan and makes no network
  request. A binary installed via cargo (under `$CARGO_INSTALL_ROOT/bin`,
  `$CARGO_HOME/bin` or `~/.cargo/bin`) is never self-replaced: `upgrade` reports
  `skipped (cargo-managed; run \`cargo install <crate> --locked --force\`)` instead, so
  cargo's `.crates.toml` metadata stays consistent. `install.sh --uninstall` is the removal
  channel.
- **Interactive:** no prompts, never reads stdin, never blocks. `--yes`/`-y` only affects
  `apt-get upgrade -y`; paid feeds need an explicit `--allow-paid`.
- **Options:** `--kebab-case`; `--` ends option parsing for every command and action;
  unknown options and extra positionals are usage errors (exit 2) for every command and
  action. `audit` accepts only `--verbose` (no hidden flags).
- **Text:** ASCII only, no colour/ANSI, no icons; one record per line; anomalies only
  (anomaly suffix on the line, healthy lines carry none); exact counts
  (`… 124 more (run `apt list --upgradable`)`); no filler or re-assurance lines.

Not implemented (follow-up): `--json` machine output for `status`/`feeds audit`, and
`--quiet`/`--verbose` for commands other than `audit` — see
`roadmap/followups/2026-12-19-cli-output.md`.
