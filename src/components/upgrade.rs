//! Upgrade component: delegates to the channel owners (Soar, apt) through the process
//! facade, audits the feeds (never applies them) and updates pantry itself.

use std::process::ExitCode;
use std::sync::Arc;

use crate::components::{feed_service, process, selfupdate_service};
use crate::contracts::process::{ProcessRunner, RunOutcome};
use crate::contracts::services::UpgradeService;
use crate::domain::upgrade::{plan, Delegate, Outcome, UpgradeArgs};
use crate::registry::Registry;

pub struct UpgradeComponent {
    registry: Arc<Registry>,
}

impl UpgradeComponent {
    pub fn new(registry: Arc<Registry>) -> Self {
        Self { registry }
    }
}

fn run_delegate(
    process: &dyn ProcessRunner,
    delegate: &Delegate,
    dry_run: bool,
    say: &dyn Fn(String),
) -> Outcome {
    say(delegate.channel.to_string());
    say(format!("  command: {}", delegate.command_line()));
    if dry_run {
        say("  would run (dry-run)".to_string());
        return Outcome::DryRun;
    }
    say("  running…".to_string());
    let args: Vec<&str> = delegate.args.iter().map(String::as_str).collect();
    match process.run_inherit(delegate.program, &args) {
        RunOutcome::Exited { success: true, .. } => {
            say("  result: ok".to_string());
            Outcome::Ok
        }
        RunOutcome::Exited {
            success: false,
            status,
        } => {
            say(format!("  result: FAILED ({status})"));
            Outcome::Failed(status)
        }
        RunOutcome::NotFound => {
            say("  not installed — skipped".to_string());
            Outcome::Skipped("not installed".to_string())
        }
        RunOutcome::Error(err) => {
            say(format!("  result: FAILED ({err})"));
            Outcome::Failed(err)
        }
    }
}

impl UpgradeService for UpgradeComponent {
    fn run(&self, opts: UpgradeArgs) -> ExitCode {
        let say = |text: String| {
            if opts.dry_run {
                println!("{text}");
            } else {
                eprintln!("{text}");
            }
        };
        say(format!(
            "pantry upgrade{} — delegating to Soar and apt, and checking its own release",
            if opts.dry_run { " (dry-run)" } else { "" }
        ));
        say(String::new());

        say("pantry (self)".to_string());
        let self_outcome = match selfupdate_service(&self.registry) {
            Ok(selfupdate) => selfupdate.run(opts.dry_run, &|text| say(text)),
            Err(_) => {
                say("  capability unavailable".to_string());
                crate::domain::version::SelfOutcome::Skipped("capability unavailable".into())
            }
        };
        say(String::new());

        let delegates = plan(opts.yes);
        let mut outcomes: Vec<(&Delegate, Outcome)> = Vec::new();
        let process = process(&self.registry);
        for delegate in &delegates {
            let outcome = match &process {
                Ok(process) => run_delegate(&**process, delegate, opts.dry_run, &say),
                Err(err) => Outcome::Failed(err.clone()),
            };
            outcomes.push((delegate, outcome));
            say(String::new());
        }

        say("Feeds (third-party apt sources — audit only; apply on request)".to_string());
        match feed_service(&self.registry) {
            Ok(feeds) => match feeds.audit_report() {
                Ok(report) => {
                    // dry-run plan goes to stdout, a live progress report to stderr
                    if opts.dry_run {
                        print!("{report}");
                    } else {
                        eprint!("{report}");
                    }
                }
                Err(err) => eprintln!("error: {err}"),
            },
            Err(err) => eprintln!("error: {err}"),
        }
        say(String::new());

        say("Summary".to_string());
        let mut failed = self_outcome.failed();
        say(format!("  pantry (self): {}", self_outcome.summary()));
        for (delegate, outcome) in &outcomes {
            if outcome.failed() {
                failed = true;
            }
            say(format!("  {}: {}", delegate.channel, outcome.summary()));
        }
        say("  feeds: audit only (apply explicitly with `pantry feeds apply <id>`)".to_string());
        say(format!(
            "  result: {}",
            if failed {
                "FAILED (a delegate failed)"
            } else if opts.dry_run {
                "dry-run (nothing run)"
            } else {
                "ok"
            }
        ));

        if failed {
            ExitCode::from(1)
        } else {
            ExitCode::SUCCESS
        }
    }
}
