//! Process facade — `std::process::Command`, the only place a child process is spawned.
//! Every run pins `LC_ALL=C` so delegated tool output is locale-stable.

use std::process::Command;

use crate::contracts::process::{CaptureOutcome, ProcessRunner, RunOutcome};

#[derive(Debug, Default)]
pub struct StdProcess;

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or(text).trim().to_string()
}

impl ProcessRunner for StdProcess {
    fn capture(&self, program: &str, args: &[&str]) -> CaptureOutcome {
        let mut command = Command::new(program);
        command.args(args).env("LC_ALL", "C");
        match command.output() {
            Ok(out) => {
                if out.status.success() {
                    CaptureOutcome::Success(String::from_utf8_lossy(&out.stdout).into_owned())
                } else {
                    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    let detail = if stderr.is_empty() {
                        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                        if stdout.is_empty() {
                            format!("exit status {}", out.status)
                        } else {
                            stdout
                        }
                    } else {
                        stderr
                    };
                    CaptureOutcome::Failed {
                        detail: first_line(&detail),
                        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => CaptureOutcome::NotFound,
            Err(err) => CaptureOutcome::Failed {
                detail: err.to_string(),
                stdout: String::new(),
            },
        }
    }

    fn run_inherit(&self, program: &str, args: &[&str]) -> RunOutcome {
        let mut command = Command::new(program);
        command.args(args).env("LC_ALL", "C");
        match command.status() {
            Ok(status) => RunOutcome::Exited {
                success: status.success(),
                status: status.to_string(),
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => RunOutcome::NotFound,
            Err(err) => RunOutcome::Error(err.to_string()),
        }
    }
}
