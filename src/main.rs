mod feeds;
mod pgp;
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
  pantry --version                 Print version
  pantry --help                    Print this help

pantry reports and delegates; it never resolves.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    print_health_warnings(&args);
    match dispatch(&args) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

/// Every pantry command except help/version and `feeds audit` (which prints its own
/// full report) runs the read-only self-check and reports feed problems on stderr.
fn print_health_warnings(args: &[String]) {
    let skip = match args.first().map(String::as_str) {
        None => true,
        Some("--help") | Some("-h") | Some("help") | Some("--version") | Some("-V") => true,
        Some("feeds") if args.get(1).map(String::as_str) == Some("audit") => true,
        _ => false,
    };
    if skip {
        return;
    }
    let warnings = feeds::health_warnings();
    if warnings.is_empty() {
        return;
    }
    eprintln!("pantry: self-check — {} issue(s):", warnings.len());
    for warning in warnings {
        eprintln!("  {warning}");
    }
}

fn dispatch(args: &[String]) -> Result<ExitCode, String> {
    let Some(command) = args.first().map(String::as_str) else {
        print!("{USAGE}");
        return Ok(ExitCode::SUCCESS);
    };

    match command {
        "status" => {
            if args.len() > 1 {
                return Err("pantry status takes no arguments".into());
            }
            Ok(status::run())
        }
        "feeds" => Ok(feeds_command(&args[1..])),
        "upgrade" => Ok(upgrade::command(&args[1..])),
        "--version" | "-V" => {
            println!("pantry {VERSION}");
            Ok(ExitCode::SUCCESS)
        }
        "--help" | "-h" | "help" => {
            print!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!(
            "pantry: unknown command '{other}'\n\n{USAGE}"
        )),
    }
}

fn feeds_command(args: &[String]) -> ExitCode {
    let Some(action) = args.first().map(String::as_str) else {
        eprintln!("usage: pantry feeds <audit|apply|remove>");
        return ExitCode::from(2);
    };

    match action {
        "audit" => {
            if args.len() > 1 {
                eprintln!("pantry feeds audit takes no arguments");
                return ExitCode::from(2);
            }
            feeds::audit()
        }
        "apply" => match parse_feed_action_args(&args[1..], true) {
            Ok((id, dry_run, allow_paid)) => feeds::apply(&id, dry_run, allow_paid),
            Err(message) => {
                eprintln!("pantry feeds apply: {message}");
                eprintln!("usage: pantry feeds apply <id> [--dry-run] [--allow-paid]");
                ExitCode::from(2)
            }
        },
        "remove" => match parse_feed_action_args(&args[1..], false) {
            Ok((id, dry_run, _)) => feeds::remove(&id, dry_run),
            Err(message) => {
                eprintln!("pantry feeds remove: {message}");
                eprintln!("usage: pantry feeds remove <id> [--dry-run]");
                ExitCode::from(2)
            }
        },
        other => {
            eprintln!("pantry: unknown feeds action '{other}'");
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
    for arg in args {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            "--allow-paid" if allow_paid_flag => allow_paid = true,
            other if other.starts_with('-') => return Err(format!("unknown option '{other}'")),
            other => {
                if id.is_some() {
                    return Err(format!("unexpected argument '{other}'"));
                }
                id = Some(other.to_string());
            }
        }
    }
    let id = id.ok_or_else(|| "missing feed id".to_string())?;
    Ok((id, dry_run, allow_paid))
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
        assert_eq!(
            dispatch(&["--version".into()]).unwrap(),
            ExitCode::SUCCESS
        );
    }

    #[test]
    fn unknown_command_is_an_error() {
        assert!(dispatch(&["nope".into()]).is_err());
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

        let args: Vec<String> = ["demo", "--allow-paid"].iter().map(|s| s.to_string()).collect();
        assert!(parse_feed_action_args(&args, false).is_err());
        let args: Vec<String> = ["--dry-run"].iter().map(|s| s.to_string()).collect();
        assert!(parse_feed_action_args(&args, true).is_err());
        let args: Vec<String> = ["a", "b"].iter().map(|s| s.to_string()).collect();
        assert!(parse_feed_action_args(&args, true).is_err());
    }
}
