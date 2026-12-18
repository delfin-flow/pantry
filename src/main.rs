mod feeds;
mod pgp;
mod status;

use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = "\
pantry — reporter and thin dispatcher over Soar, apt and pantry feeds

Usage:
  pantry status                    Read-only report for all three channels
  pantry feeds <audit|apply|remove> Manage third-party apt sources (stories 06-07)
  pantry upgrade                   Delegate updates to Soar and apt (story 08)
  pantry --version                 Print version
  pantry --help                    Print this help

pantry reports and delegates; it never resolves.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match dispatch(&args) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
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
        "upgrade" => {
            if args.len() > 1 {
                return Err("pantry upgrade takes no arguments yet".into());
            }
            eprintln!("pantry upgrade: not implemented yet (story 08)");
            Ok(ExitCode::from(1))
        }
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
        "apply" | "remove" => {
            eprintln!("pantry feeds {action}: not implemented yet (story 07)");
            ExitCode::from(1)
        }
        other => {
            eprintln!("pantry: unknown feeds action '{other}'");
            eprintln!("usage: pantry feeds <audit|apply|remove>");
            ExitCode::from(2)
        }
    }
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
}
