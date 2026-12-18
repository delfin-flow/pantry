//! `pantry upgrade` — thin dispatcher over the channel owners.
//!
//! Release-assets are handed to Soar (`soar update`), apt-native packages to
//! `apt-get upgrade`, and the feed registry is only audited here — enabling a
//! feed stays an explicit `pantry feeds apply <id>`. pantry never resolves
//! versions or re-derives package state.

use std::process::{Command, ExitCode, ExitStatus};

/// Options accepted by `pantry upgrade`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpgradeArgs {
    pub yes: bool,
    pub dry_run: bool,
}

/// One channel delegation: which program runs with which arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delegate {
    pub channel: &'static str,
    pub program: &'static str,
    pub args: Vec<String>,
}

impl Delegate {
    pub fn command_line(&self) -> String {
        let mut line = self.program.to_string();
        for arg in &self.args {
            line.push(' ');
            line.push_str(arg);
        }
        line
    }
}

/// The exact delegation plan for the two channel owners.
///
/// Feeds are deliberately absent: `upgrade` only audits their state; applying
/// a feed remains an explicit `pantry feeds apply <id>` action.
pub fn plan(yes: bool) -> Vec<Delegate> {
    let mut apt_args = vec!["upgrade".to_string()];
    if yes {
        apt_args.push("-y".to_string());
    }
    vec![
        Delegate {
            channel: "release-assets (Soar)",
            program: "soar",
            args: vec![
                "update".to_string(),
                "--no-color".to_string(),
                "--no-progress".to_string(),
            ],
        },
        Delegate {
            channel: "apt-native (apt)",
            program: "apt-get",
            args: apt_args,
        },
    ]
}

pub fn parse_args(args: &[String]) -> Result<UpgradeArgs, String> {
    let mut opts = UpgradeArgs {
        yes: false,
        dry_run: false,
    };
    for arg in args {
        match arg.as_str() {
            "--yes" | "-y" => opts.yes = true,
            "--dry-run" => opts.dry_run = true,
            other if other.starts_with('-') => return Err(format!("unknown option '{other}'")),
            other => return Err(format!("unexpected argument '{other}'")),
        }
    }
    Ok(opts)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    DryRun,
    Skipped(String),
    Failed(String),
}

impl Outcome {
    fn failed(&self) -> bool {
        matches!(self, Outcome::Failed(_))
    }

    fn summary(&self) -> String {
        match self {
            Outcome::Ok => "ok".to_string(),
            Outcome::DryRun => "dry-run (not run)".to_string(),
            Outcome::Skipped(reason) => format!("skipped ({reason})"),
            Outcome::Failed(reason) => format!("FAILED ({reason})"),
        }
    }
}

fn interpret_status(status: ExitStatus) -> Outcome {
    if status.success() {
        Outcome::Ok
    } else {
        Outcome::Failed(format!("{status}"))
    }
}

fn run_delegate(delegate: &Delegate, dry_run: bool) -> Outcome {
    println!("{}", delegate.channel);
    println!("  command: {}", delegate.command_line());
    if dry_run {
        println!("  would run (dry-run)");
        return Outcome::DryRun;
    }

    println!("  running…");
    match Command::new(delegate.program).args(&delegate.args).status() {
        Ok(status) => match interpret_status(status) {
            Outcome::Ok => {
                println!("  result: ok");
                Outcome::Ok
            }
            Outcome::Failed(reason) => {
                println!("  result: FAILED ({reason})");
                Outcome::Failed(reason)
            }
            other => other,
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            println!("  not installed — skipped");
            Outcome::Skipped("not installed".to_string())
        }
        Err(err) => {
            println!("  result: FAILED ({err})");
            Outcome::Failed(err.to_string())
        }
    }
}

/// `pantry upgrade [--yes] [--dry-run]`.
pub fn command(args: &[String]) -> ExitCode {
    let opts = match parse_args(args) {
        Ok(opts) => opts,
        Err(message) => {
            eprintln!("pantry upgrade: {message}");
            eprintln!("usage: pantry upgrade [--yes] [--dry-run]");
            return ExitCode::from(2);
        }
    };
    run(opts)
}

pub fn run(opts: UpgradeArgs) -> ExitCode {
    println!(
        "pantry upgrade{} — delegating to Soar and apt (pantry never resolves)\n",
        if opts.dry_run { " (dry-run)" } else { "" }
    );

    let delegates = plan(opts.yes);
    let mut outcomes: Vec<(&Delegate, Outcome)> = Vec::new();
    for delegate in &delegates {
        let outcome = run_delegate(delegate, opts.dry_run);
        outcomes.push((delegate, outcome));
        println!();
    }

    println!("Feeds (third-party apt sources — audit only; apply on request)");
    let _ = crate::feeds::audit();
    println!();

    println!("Summary");
    let mut failed = false;
    for (delegate, outcome) in &outcomes {
        if outcome.failed() {
            failed = true;
        }
        println!("  {}: {}", delegate.channel, outcome.summary());
    }
    println!("  feeds: audit only (apply explicitly with `pantry feeds apply <id>`)");
    println!(
        "  result: {}",
        if failed {
            "FAILED (a delegate failed)"
        } else if opts.dry_run {
            "dry-run (nothing run)"
        } else {
            "ok"
        }
    );

    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn plan_routes_each_channel_to_its_owner() {
        let plan = plan(false);
        assert_eq!(plan.len(), 2);

        assert_eq!(plan[0].channel, "release-assets (Soar)");
        assert_eq!(plan[0].program, "soar");
        assert_eq!(
            plan[0].args,
            vec!["update", "--no-color", "--no-progress"]
        );

        assert_eq!(plan[1].channel, "apt-native (apt)");
        assert_eq!(plan[1].program, "apt-get");
        assert_eq!(plan[1].args, vec!["upgrade"]);

        // Feeds are never applied by upgrade; they are audited only.
        assert!(plan
            .iter()
            .all(|delegate| delegate.program != "pantry" && delegate.channel != "feeds"));
    }

    #[test]
    fn yes_passes_non_interactive_flag_to_apt_only() {
        let plan = plan(true);
        assert_eq!(plan[0].args, vec!["update", "--no-color", "--no-progress"]);
        assert_eq!(plan[1].args, vec!["upgrade", "-y"]);
        assert_eq!(plan[1].command_line(), "apt-get upgrade -y");
        assert_eq!(
            plan[0].command_line(),
            "soar update --no-color --no-progress"
        );
    }

    #[test]
    fn parses_upgrade_flags_and_rejects_extras() {
        assert_eq!(
            parse_args(&[]).unwrap(),
            UpgradeArgs {
                yes: false,
                dry_run: false
            }
        );
        assert_eq!(
            parse_args(&strings(&["--yes", "--dry-run"])).unwrap(),
            UpgradeArgs {
                yes: true,
                dry_run: true
            }
        );
        assert_eq!(
            parse_args(&strings(&["-y"])).unwrap(),
            UpgradeArgs {
                yes: true,
                dry_run: false
            }
        );
        assert!(parse_args(&strings(&["--nope"])).is_err());
        assert!(parse_args(&strings(&["extra"])).is_err());
    }

    #[test]
    fn exit_status_maps_to_ok_or_failure() {
        let ok = Command::new("true").status().unwrap();
        assert_eq!(interpret_status(ok), Outcome::Ok);

        let fail = Command::new("false").status().unwrap();
        assert!(matches!(interpret_status(fail), Outcome::Failed(_)));
    }
}
