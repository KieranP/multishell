//! Which of the services' tools this host has, looked up on the login shell's
//! PATH now and then, so one installed later is found.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;

use multishell_core::model::settings::ServiceIntegration;

use super::tool_runner::InstalledTool;
use super::{circleci, github};
use crate::executable::find_executable;
use crate::login_environment::LoginEnvironment;

/// `circleci`'s file as its links lead, whose version a package manager's
/// upgrade replaces behind the same path.
type RealExecutable = PathBuf;

#[derive(Clone, Default)]
pub(super) struct InstalledTools {
    gh: Option<InstalledTool>,
    circleci: Option<(InstalledTool, RealExecutable)>,
    /// Whether each `circleci` found has the run commands, once it has said.
    can_read_runs: HashMap<RealExecutable, bool>,
}

/// What a project's reads go through: each tool installed, able to read, and
/// turned on for it.
#[derive(Clone)]
pub(super) struct ProjectTools {
    pub(super) gh: Option<InstalledTool>,
    pub(super) circleci: Option<InstalledTool>,
}

impl ProjectTools {
    pub(super) fn is_empty(&self) -> bool {
        self.gh.is_none() && self.circleci.is_none()
    }
}

impl InstalledTools {
    /// Blocks on a stat for each folder of the PATH.
    pub(super) fn find(environment: Arc<LoginEnvironment>) -> InstalledTools {
        let on_path = |integration: ServiceIntegration| {
            let path = OsStr::new(environment.path()?);
            find_executable(integration.executable_name(), path)
        };
        InstalledTools {
            gh: on_path(ServiceIntegration::GitHub).map(|executable| InstalledTool {
                executable,
                environment: environment.clone(),
                quiet: github::QUIET_VARIABLES,
                failure_in: github::failure_in,
            }),
            circleci: on_path(ServiceIntegration::CircleCi).map(|executable| {
                let real = executable
                    .canonicalize()
                    .unwrap_or_else(|_| executable.clone());
                let tool = InstalledTool {
                    executable,
                    environment: environment.clone(),
                    quiet: circleci::QUIET_VARIABLES,
                    failure_in: circleci::failure_in,
                };
                (tool, real)
            }),
            can_read_runs: HashMap::new(),
        }
    }

    /// `found` in place of these, keeping what is known of the versions;
    /// whether any tool is another.
    pub(super) fn replace_with(&mut self, found: InstalledTools) -> bool {
        let executables = |tools: &InstalledTools| {
            (
                tools.gh.as_ref().map(|it| it.executable.clone()),
                tools.circleci.as_ref().map(|(_, real)| real.clone()),
            )
        };
        let is_other = executables(self) != executables(&found);
        self.gh = found.gh;
        self.circleci = found.circleci;
        is_other
    }

    pub(super) fn gh(&self) -> Option<&InstalledTool> {
        self.gh.as_ref()
    }

    pub(super) fn circleci(&self) -> Option<&InstalledTool> {
        self.circleci.as_ref().map(|(tool, _)| tool)
    }

    pub(super) fn unchecked_circleci(&self) -> Option<(InstalledTool, RealExecutable)> {
        self.circleci
            .clone()
            .filter(|(_, real)| !self.can_read_runs.contains_key(real))
    }

    /// No until its version has said so.
    pub(super) fn can_read_ci_runs(&self) -> bool {
        let real = self.circleci.as_ref().map(|(_, real)| real);
        real.is_some_and(|it| self.can_read_runs.get(it) == Some(&true))
    }

    /// Whether the `circleci` in use turned out to read.
    pub(super) fn record_check(&mut self, checked: RealExecutable, can_read: bool) -> bool {
        let is_in_use = self
            .circleci
            .as_ref()
            .is_some_and(|(_, real)| *real == checked);
        self.can_read_runs.insert(checked, can_read);
        is_in_use && can_read
    }

    pub(super) fn for_project(&self, enabled: &[ServiceIntegration]) -> ProjectTools {
        let is_on = |integration| enabled.contains(&integration);
        ProjectTools {
            gh: self
                .gh
                .clone()
                .filter(|_| is_on(ServiceIntegration::GitHub)),
            circleci: self
                .circleci
                .clone()
                .filter(|_| is_on(ServiceIntegration::CircleCi) && self.can_read_ci_runs())
                .map(|(tool, _)| tool),
        }
    }
}
