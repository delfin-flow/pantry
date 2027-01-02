//! Process-runner contract: every delegated tool call goes through this facade.

/// Outcome of a captured run (`program args` with stdout/stderr collected).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureOutcome {
    /// The command ran and exited 0; the payload is its stdout.
    Success(String),
    /// The command ran and failed (non-zero exit), or could not be spawned for a
    /// reason other than absence. `detail` is a one-line reason; `stdout` is kept
    /// because some tools print their results before exiting non-zero.
    Failed {
        detail: String,
        stdout: String,
    },
    NotFound,
}

/// Outcome of an inherited-stdio run (interactive delegates, editors, launchers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    Exited { success: bool, status: String },
    NotFound,
    Error(String),
}

/// Runs external programs. Implementations pin `LC_ALL=C` so every parsed output is
/// locale-stable (AR-29) and never conflate absence with failure.
pub trait ProcessRunner: Send + Sync {
    fn capture(&self, program: &str, args: &[&str]) -> CaptureOutcome;
    fn run_inherit(&self, program: &str, args: &[&str]) -> RunOutcome;
}
