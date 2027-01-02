//! Help and usage texts — the CLI contract's presentation layer.

pub const USAGE: &str = "\
pantry — reporter and thin dispatcher over Soar, apt and pantry feeds

Usage:
  pantry status                    Read-only report for all three channels
  pantry feeds audit               Read-only report of declared/present apt feeds
  pantry feeds apply <id> [--dry-run] [--allow-paid]
                                   Write the scoped .sources + key; print the next steps
  pantry feeds remove <id> [--dry-run]
                                   Delete only pantry's two files (packages stay)
  pantry upgrade [--yes] [--dry-run]
                                   Delegate upgrades to Soar and apt; audit feeds
  pantry audit [--verbose]
                                   Read-only survey: software not managed by any channel
  pantry config <test|fresh|open>  Check, reset or open ~/.config/pantry/config.toml
  pantry profile <list|show|test|apply>
                                   Shared app/version profiles: list, inspect, apply
  pantry --version                 Print version
  pantry --help                    Print this help

exit codes: 0 ok · 1 failed · 2 usage error
pantry reports and delegates; it never resolves.
";

pub const HELP_FEEDS: &str = "\
pantry feeds — third-party apt source registry

Usage:
  pantry feeds <audit|apply|remove>
  pantry feeds audit                        read-only report
  pantry feeds apply <id> [--dry-run] [--allow-paid]
  pantry feeds remove <id> [--dry-run]
";

pub const HELP_STATUS: &str = "\
pantry status — read-only report for Soar, apt and pantry feeds

Usage:
  pantry status
";

pub const HELP_FEEDS_AUDIT: &str = "\
pantry feeds audit — read-only report of declared and present apt feeds

Usage:
  pantry feeds audit
";

pub const HELP_FEEDS_APPLY: &str = "\
pantry feeds apply — write the scoped .sources + key for a feed and print the next steps

Usage:
  pantry feeds apply <id> [--dry-run] [--allow-paid]

Options:
  --dry-run      print the files and next steps without writing anything
  --allow-paid   allow a paid/licence-gated feed
";

pub const HELP_FEEDS_REMOVE: &str = "\
pantry feeds remove — delete pantry's two files for a feed (packages stay installed)

Usage:
  pantry feeds remove <id> [--dry-run]

Options:
  --dry-run      print what would be deleted without deleting anything
";

pub const HELP_PROFILE: &str = "\
pantry profile — shared app/version profiles (company or team policy)

Usage:
  pantry profile <list|show|test|apply>
  pantry profile list                       discovered profiles and which are active
  pantry profile show <id>                  profile content and channel availability
  pantry profile test <id>                  validate a profile file and its channels
  pantry profile apply <id> [--dry-run]     check pins against installed state and delegate:
                                            `soar install <pkg>@<version>:<repo>`; apt is
                                            printed as a manual command

Profiles live in ~/.config/pantry/profiles/<id>.toml or come installed by a Soar channel
package (share/pantry/profiles/<id>.toml — the channel's signed metadata is the signature).
Select active profiles in ~/.config/pantry/config.toml:
  [profile]
  active = [\"base\", \"acme\"]      # later entries win on conflicts
Precedence: profile channels (later wins) > other Soar repos (later wins) > pantry default
channel > apt. Host [pin]/[channel] entries win over every profile.
";

pub const HELP_CONFIG: &str = "\
pantry config — check, reset or open ~/.config/pantry/config.toml

Usage:
  pantry config <test|fresh|open>
  pantry config test               validate the config (prints the path and counts)
  pantry config fresh [--force]    write the example config (existing kept as a .bak)
  pantry config open               open the config in $VISUAL/$EDITOR (creates the example if missing)

The config is hand-edited: [audit] ignore/paths, [pin], [channel], [profile] active.
";

pub const HELP_AUDIT: &str = "\
pantry audit — read-only survey of software not managed by apt, Soar or pantry feeds

Usage:
  pantry audit [--verbose]

Options:
  --verbose      also print the matching candidates tried, the matched package and
                 the wrong-match issue link per item

Hand-edited config: ~/.config/pantry/config.toml
  [audit] ignore = [\"~/.local/bin/tool\", \"name\"]
  [audit] paths  = [\"~/opt-tools\"]
  [pin]   package = \"version\"
  [channel] package = \"repo\" | \"apt\"
";

pub const HELP_UPGRADE: &str = "\
pantry upgrade — delegate upgrades to Soar and apt, audit the feeds

Usage:
  pantry upgrade [--yes] [--dry-run]

Options:
  --yes, -y      pass -y to apt-get upgrade
  --dry-run      print the plan without running anything
";
