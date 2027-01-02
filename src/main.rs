mod audit;
mod config;
mod feeds;
mod jsonlite;
mod path;
mod pgp;
mod profile;
mod selfupdate;
mod status;
mod upgrade;

use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "\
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

const HELP_FEEDS: &str = "\
pantry feeds — third-party apt source registry

Usage:
  pantry feeds <audit|apply|remove>
  pantry feeds audit                        read-only report
  pantry feeds apply <id> [--dry-run] [--allow-paid]
  pantry feeds remove <id> [--dry-run]
";

const HELP_STATUS: &str = "\
pantry status — read-only report for Soar, apt and pantry feeds

Usage:
  pantry status
";

const HELP_FEEDS_AUDIT: &str = "\
pantry feeds audit — read-only report of declared and present apt feeds

Usage:
  pantry feeds audit
";

const HELP_FEEDS_APPLY: &str = "\
pantry feeds apply — write the scoped .sources + key for a feed and print the next steps

Usage:
  pantry feeds apply <id> [--dry-run] [--allow-paid]

Options:
  --dry-run      print the files and next steps without writing anything
  --allow-paid   allow a paid/licence-gated feed
";

const HELP_FEEDS_REMOVE: &str = "\
pantry feeds remove — delete pantry's two files for a feed (packages stay installed)

Usage:
  pantry feeds remove <id> [--dry-run]

Options:
  --dry-run      print what would be deleted without deleting anything
";

const HELP_PROFILE: &str = "\
pantry profile — shared app/version profiles (company or team policy)

Usage:
  pantry profile <list|show|test|apply>
  pantry profile list                       discovered profiles and which are active
  pantry profile show <id>                  profile content and channel availability
  pantry profile test <id>                  validate a profile file
  pantry profile apply <id> [--dry-run]     check pins against installed state and delegate:
                                            `soar install <pkg>@<version>:<repo>`; apt is
                                            printed as a manual command

Profiles live in ~/.config/pantry/profiles/<id>.toml or come installed by a Soar channel
package (share/pantry/profiles/<id>.toml — the channel's signed metadata is the signature).
Select active profiles in ~/.config/pantry/config.toml:
  [profile]
  active = [\"base\", \"acme\"]      # later entries win on conflicts
Precedence: profile channels (later wins) > other Soar repos (later wins) > pantry default
channel > apt. Host [pin] entries win over every profile.
";

const HELP_CONFIG: &str = "\
pantry config — check, reset or open ~/.config/pantry/config.toml

Usage:
  pantry config <test|fresh|open>
  pantry config test               validate the config (prints the path and counts)
  pantry config fresh [--force]    write the example config (existing kept as .bak with --force)
  pantry config open               open the config in $VISUAL/$EDITOR (creates the example if missing)

The config is hand-edited: [audit] ignore = [...] and [pin] <package> = \"<version>\".
";

const HELP_AUDIT: &str = "\
pantry audit — read-only survey of software not managed by apt, Soar or pantry feeds

Usage:
  pantry audit [--verbose]

Options:
  --verbose      also print the matching candidates tried, the matched package and
                 the wrong-match issue link per item

Hand-edited config: ~/.config/pantry/config.toml
  [audit] ignore = [\"~/.local/bin/tool\", \"name\"]
  [pin]   package = \"version\"
";

const HELP_UPGRADE: &str = "\
pantry upgrade — delegate upgrades to Soar and apt, audit the feeds

Usage:
  pantry upgrade [--yes] [--dry-run]

Options:
  --yes, -y      pass -y to apt-get upgrade
  --dry-run      print the plan without running anything
";

/// A closed pipe (`pantry status | head -1`) must end the process quietly, not with
/// Rust's ignored-SIGPIPE panic/EPIPE error. Reset SIGPIPE to the default on Unix.
#[cfg(unix)]
fn reset_sigpipe() {
    unsafe extern "C" {
        fn signal(sig: i32, handler: usize) -> usize;
    }
    // SIGPIPE = 13, SIG_DFL = 0 on every Unix target this crate builds for.
    unsafe {
        signal(13, 0);
    }
}

#[cfg(not(unix))]
fn reset_sigpipe() {}

fn main() -> ExitCode {
    reset_sigpipe();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match dispatch(&args) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    };
    // Usage errors (exit 2) and help/version stay clean; a real command ends with a
    // one-line self-check summary on stderr when there are feed issues.
    if code != ExitCode::from(2) && !is_self_check_exempt(&args) {
        print_health_summary();
    }
    code
}

fn is_self_check_exempt(args: &[String]) -> bool {
    if args.iter().any(|arg| is_help_flag(arg)) {
        return true;
    }
    match args.first().map(String::as_str) {
        None => true,
        Some("--version") | Some("-V") => true,
        Some("feeds") if args.get(1).map(String::as_str) == Some("audit") => true,
        Some("audit") => true,
        _ => false,
    }
}

fn print_health_summary() {
    if let Some(warning) = path::path_warning() {
        eprintln!("pantry: {warning}");
    }
    let warnings = feeds::health_warnings();
    if warnings.is_empty() {
        return;
    }
    eprintln!(
        "pantry: self-check — {} feed issue(s); run 'pantry feeds audit'",
        warnings.len()
    );
}

fn is_help_flag(arg: &str) -> bool {
    matches!(arg, "--help" | "-h" | "help")
}

/// Whether a help flag appears before a `--` option terminator.
pub(crate) fn help_requested(args: &[String]) -> bool {
    for arg in args {
        if arg == "--" {
            break;
        }
        if is_help_flag(arg) {
            return true;
        }
    }
    false
}

fn dispatch(args: &[String]) -> Result<ExitCode, String> {
    let Some(command) = args.first().map(String::as_str) else {
        print!("{USAGE}");
        return Ok(ExitCode::SUCCESS);
    };

    match command {
        "status" => {
            if help_requested(&args[1..]) {
                print!("{HELP_STATUS}");
                return Ok(ExitCode::SUCCESS);
            }
            let mut positional_only = false;
            for arg in &args[1..] {
                if !positional_only && arg == "--" {
                    positional_only = true;
                    continue;
                }
                return Err(
                    "error: status takes no arguments\nhint: run 'pantry status --help'\nusage: pantry status"
                        .into(),
                );
            }
            Ok(status::run())
        }
        "feeds" => Ok(feeds_command(&args[1..])),
        "upgrade" => Ok(upgrade::command(&args[1..])),
        "audit" => Ok(audit::command(&args[1..])),
        "config" => Ok(config::command(&args[1..])),
        "profile" => Ok(profile::command(&args[1..])),
        "--version" | "-V" => {
            println!("pantry {VERSION}");
            Ok(ExitCode::SUCCESS)
        }
        "--help" | "-h" | "help" => {
            print!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        other => {
            let mut message = format!("error: unknown command '{other}'");
            if let Some(suggestion) = closest_command(other) {
                message.push_str(&format!("\nhint: did you mean '{suggestion}'?"));
            }
            message.push_str(
                "\nhint: run 'pantry --help' for the commands\nusage: pantry <status|feeds|upgrade|audit|config|profile>",
            );
            Err(message)
        }
    }
}

/// The nearest top-level command within edit distance 2, for a "did you mean" hint.
fn closest_command(input: &str) -> Option<&'static str> {
    const COMMANDS: [&str; 6] = ["status", "feeds", "upgrade", "audit", "config", "profile"];
    COMMANDS
        .iter()
        .map(|candidate| (*candidate, edit_distance(input, candidate)))
        .filter(|(_, distance)| *distance <= 2)
        .min_by_key(|(_, distance)| *distance)
        .map(|(candidate, _)| candidate)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

fn feeds_command(args: &[String]) -> ExitCode {
    let (action, rest, options_ended) = if args.first().map(String::as_str) == Some("--") {
        (args.get(1).map(String::as_str), &args[2..], true)
    } else {
        (
            args.first().map(String::as_str),
            args.get(1..).unwrap_or(&[]),
            false,
        )
    };
    let Some(action) = action else {
        eprintln!("error: missing feeds action");
        eprintln!("hint: run 'pantry feeds --help'");
        eprintln!("usage: pantry feeds <audit|apply|remove>");
        return ExitCode::from(2);
    };

    if !options_ended && is_help_flag(action) {
        print!("{HELP_FEEDS}");
        return ExitCode::SUCCESS;
    }

    match action {
        "audit" => {
            if help_requested(rest) {
                print!("{HELP_FEEDS_AUDIT}");
                return ExitCode::SUCCESS;
            }
            let mut positional_only = false;
            for arg in rest {
                if !positional_only && arg == "--" {
                    positional_only = true;
                    continue;
                }
                eprintln!("error: feeds audit takes no arguments");
                eprintln!("hint: run 'pantry feeds audit --help'");
                eprintln!("usage: pantry feeds audit");
                return ExitCode::from(2);
            }
            feeds::audit()
        }
        "apply" => {
            if help_requested(rest) {
                print!("{HELP_FEEDS_APPLY}");
                return ExitCode::SUCCESS;
            }
            match parse_feed_action_args(rest, true) {
                Ok((id, dry_run, allow_paid)) => feeds::apply(&id, dry_run, allow_paid),
                Err(message) => {
                    eprintln!("error: {message}");
                    eprintln!("hint: run 'pantry feeds apply --help'");
                    eprintln!("usage: pantry feeds apply <id> [--dry-run] [--allow-paid]");
                    ExitCode::from(2)
                }
            }
        }
        "remove" => {
            if help_requested(rest) {
                print!("{HELP_FEEDS_REMOVE}");
                return ExitCode::SUCCESS;
            }
            match parse_feed_action_args(rest, false) {
                Ok((id, dry_run, _)) => feeds::remove(&id, dry_run),
                Err(message) => {
                    eprintln!("error: {message}");
                    eprintln!("hint: run 'pantry feeds remove --help'");
                    eprintln!("usage: pantry feeds remove <id> [--dry-run]");
                    ExitCode::from(2)
                }
            }
        }
        other => {
            let mut message = format!("error: unknown feeds action '{other}'");
            if let Some(suggestion) = ["audit", "apply", "remove"]
                .iter()
                .map(|candidate| (*candidate, edit_distance(other, candidate)))
                .filter(|(_, distance)| *distance <= 2)
                .min_by_key(|(_, distance)| *distance)
                .map(|(candidate, _)| candidate)
            {
                message.push_str(&format!("\nhint: did you mean '{suggestion}'?"));
            }
            eprintln!("{message}");
            eprintln!("hint: run 'pantry feeds --help'");
            eprintln!("usage: pantry feeds <audit|apply|remove>");
            ExitCode::from(2)
        }
    }
}

fn parse_feed_action_args(
    args: &[String],
    allow_paid_flag: bool,
) -> Result<(String, bool, bool), String> {
    let mut id: Option<String> = None;
    let mut dry_run = false;
    let mut allow_paid = false;
    let mut positional_only = false;
    for arg in args {
        if positional_only {
            set_feed_id(&mut id, arg)?;
            continue;
        }
        match arg.as_str() {
            "--" => positional_only = true,
            "--dry-run" => dry_run = true,
            "--allow-paid" if allow_paid_flag => allow_paid = true,
            other if other.starts_with('-') => return Err(format!("unknown option '{other}'")),
            other => set_feed_id(&mut id, other)?,
        }
    }
    let id = id.ok_or_else(|| "missing feed id".to_string())?;
    Ok((id, dry_run, allow_paid))
}

fn set_feed_id(id: &mut Option<String>, value: &str) -> Result<(), String> {
    if id.is_some() {
        return Err(format!("unexpected argument '{value}'"));
    }
    *id = Some(value.to_string());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_rejects_arguments() {
        assert!(dispatch(&["status".into(), "extra".into()]).is_err());
    }

    #[test]
    fn version_is_ok() {
        assert_eq!(dispatch(&["--version".into()]).unwrap(), ExitCode::SUCCESS);
    }

    #[test]
    fn unknown_command_is_an_error_with_a_suggestion() {
        let err = dispatch(&["statsu".into()]).unwrap_err();
        assert!(err.starts_with("error: unknown command 'statsu'"));
        assert!(err.contains("did you mean 'status'?"));
        assert!(!err.contains("Usage:"));
    }

    #[test]
    fn subcommand_help_is_ok() {
        for args in [
            vec!["status", "--help"],
            vec!["feeds", "--help"],
            vec!["feeds", "audit", "--help"],
            vec!["feeds", "apply", "-h"],
            vec!["feeds", "remove", "--help"],
            vec!["upgrade", "--help"],
        ] {
            let args: Vec<String> = args.into_iter().map(String::from).collect();
            assert_eq!(dispatch(&args).unwrap(), ExitCode::SUCCESS, "{args:?}");
        }
    }

    #[test]
    fn parses_feeds_apply_flags() {
        let args: Vec<String> = ["demo", "--dry-run", "--allow-paid"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let (id, dry_run, allow_paid) = parse_feed_action_args(&args, true).unwrap();
        assert_eq!(id, "demo");
        assert!(dry_run);
        assert!(allow_paid);

        let args: Vec<String> = ["demo", "--allow-paid"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(parse_feed_action_args(&args, false).is_err());
        let args: Vec<String> = ["--dry-run"].iter().map(|s| s.to_string()).collect();
        assert!(parse_feed_action_args(&args, true).is_err());
        let args: Vec<String> = ["a", "b"].iter().map(|s| s.to_string()).collect();
        assert!(parse_feed_action_args(&args, true).is_err());
    }

    #[test]
    fn double_dash_ends_option_parsing() {
        let args: Vec<String> = ["--", "--weird-id"].iter().map(|s| s.to_string()).collect();
        let (id, dry_run, _) = parse_feed_action_args(&args, true).unwrap();
        assert_eq!(id, "--weird-id");
        assert!(!dry_run);
    }
}
