//! Boot: the single wiring point. Constructs the facades and components, registers
//! every capability in the registry, then runs the CLI surface. Nothing else
//! constructs a component.

use std::process::ExitCode;
use std::sync::Arc;

use crate::commands;
use crate::components::audit::AuditComponent;
use crate::components::config::ConfigComponent;
use crate::components::feeds::FeedComponent;
use crate::components::profile::ProfileComponent;
use crate::components::selfupdate::SelfUpdateComponent;
use crate::components::status::StatusComponent;
use crate::components::upgrade::UpgradeComponent;
use crate::contracts::env::Environment;
use crate::contracts::filesystem::FileSystem;
use crate::contracts::process::ProcessRunner;
use crate::contracts::release::ReleaseChannel;
use crate::contracts::services::{
    AuditService, ConfigService, FeedService, ProfileService, SelfUpdateService, StatusService,
    UpgradeService,
};
use crate::facades::env::StdEnvironment;
use crate::facades::filesystem::StdFilesystem;
use crate::facades::process::StdProcess;
use crate::facades::release::CurlRelease;
use crate::registry::Registry;

/// Build the application registry: all foundational contracts first, then the services.
pub fn build_registry() -> Arc<Registry> {
    let registry = Arc::new(Registry::new());
    let process: Arc<dyn ProcessRunner> = Arc::new(StdProcess);

    // Foundation capabilities (every external dependency behind a contract).
    registry.register::<Arc<dyn ProcessRunner>>(process.clone());
    registry.register::<Arc<dyn FileSystem>>(Arc::new(StdFilesystem));
    registry.register::<Arc<dyn Environment>>(Arc::new(StdEnvironment));
    registry.register::<Arc<dyn ReleaseChannel>>(Arc::new(CurlRelease::new(process)));

    // Service capabilities (components over the contracts).
    registry.register::<Arc<dyn ConfigService>>(Arc::new(ConfigComponent::new(registry.clone())));
    registry.register::<Arc<dyn FeedService>>(Arc::new(FeedComponent::new(registry.clone())));
    registry.register::<Arc<dyn ProfileService>>(Arc::new(ProfileComponent::new(registry.clone())));
    registry.register::<Arc<dyn StatusService>>(Arc::new(StatusComponent::new(registry.clone())));
    registry.register::<Arc<dyn AuditService>>(Arc::new(AuditComponent::new(registry.clone())));
    registry.register::<Arc<dyn SelfUpdateService>>(Arc::new(SelfUpdateComponent::new(
        registry.clone(),
    )));
    registry.register::<Arc<dyn UpgradeService>>(Arc::new(UpgradeComponent::new(registry.clone())));
    registry
}

/// Run one CLI invocation.
pub fn run(args: &[String]) -> ExitCode {
    let registry = build_registry();
    let code = match commands::dispatch(&registry, args) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    };
    // Usage errors (exit 2) and help/version stay clean; a real command ends with a
    // one-line self-check summary on stderr when there are feed issues.
    if code != ExitCode::from(2) && !commands::is_self_check_exempt(args) {
        commands::print_health_summary(&registry);
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dispatch(args: &[&str]) -> Result<ExitCode, String> {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        commands::dispatch(&build_registry(), &args)
    }

    #[test]
    fn status_rejects_arguments() {
        assert_eq!(dispatch(&["status", "extra"]).unwrap(), ExitCode::from(2));
    }

    #[test]
    fn version_is_ok() {
        assert_eq!(dispatch(&["--version"]).unwrap(), ExitCode::SUCCESS);
    }

    #[test]
    fn unknown_command_is_an_error_with_a_suggestion() {
        let err = dispatch(&["statsu"]).unwrap_err();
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
            vec!["profile", "--help"],
            vec!["config", "--help"],
            vec!["audit", "--help"],
        ] {
            assert_eq!(dispatch(&args).unwrap(), ExitCode::SUCCESS, "{args:?}");
        }
    }

    #[test]
    fn help_alias_is_positional_to_the_action_slot() {
        // `help` in the action slot prints the help; as an id it is an id.
        assert_eq!(dispatch(&["feeds", "help"]).unwrap(), ExitCode::SUCCESS);
        assert_eq!(
            dispatch(&["profile", "show", "help"]).unwrap(),
            ExitCode::from(1)
        );
        // and `--` before the action is accepted
        assert_eq!(
            dispatch(&["profile", "--", "list"]).unwrap(),
            ExitCode::SUCCESS
        );
    }
}
