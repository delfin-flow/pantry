//! Pure upgrade plan: which channel owner runs which command. Feeds are never applied
//! by `upgrade` — they are only audited.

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
    let mut positional_only = false;
    for arg in args {
        if positional_only {
            return Err(format!("unexpected argument '{arg}'"));
        }
        match arg.as_str() {
            "--" => positional_only = true,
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
    pub fn failed(&self) -> bool {
        matches!(self, Outcome::Failed(_))
    }

    pub fn summary(&self) -> String {
        match self {
            Outcome::Ok => "ok".to_string(),
            Outcome::DryRun => "dry-run (not run)".to_string(),
            Outcome::Skipped(reason) => format!("skipped ({reason})"),
            Outcome::Failed(reason) => format!("FAILED ({reason})"),
        }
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
        assert_eq!(plan[0].args, vec!["update", "--no-color", "--no-progress"]);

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
    fn double_dash_ends_option_parsing() {
        assert_eq!(
            parse_args(&strings(&["--yes", "--"])).unwrap(),
            UpgradeArgs {
                yes: true,
                dry_run: false
            }
        );
        assert!(parse_args(&strings(&["--", "--yes"])).is_err());
        assert!(parse_args(&strings(&["--", "extra"])).is_err());
    }
}
