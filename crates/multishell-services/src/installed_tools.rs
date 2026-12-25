//! Which of the services' tools this machine has, looked up on the login shell's
//! PATH now and then, so one installed later is found.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use multishell_core::model::settings::ServiceIntegration;
use multishell_daemon::LoginEnvironment;

use super::blocking;
use super::readings::ServiceReadFailure;
use super::stand_in::ServiceStandIn;
use super::tool_runner::{InstalledTool, ToolProgram};

/// `circleci`'s file as its links lead, whose version a package manager's
/// upgrade replaces behind the same path.
type RealExecutable = PathBuf;

#[derive(Clone, Default)]
pub(super) struct InstalledTools {
    gh: Option<ToolProgram>,
    circleci: Option<(ToolProgram, RealExecutable)>,
    /// Whether each `circleci` found has the run commands, once it has said.
    can_read_runs: HashMap<RealExecutable, bool>,
    /// Answers for both, installed or not, while it is there.
    stand_in: Option<Arc<ServiceStandIn>>,
}

/// Where a call outside the watch finds its tools.
#[derive(Clone)]
pub(crate) enum ToolSource {
    LoginShell(Arc<LoginEnvironment>),
    StandIn(Arc<ServiceStandIn>),
}

impl ToolSource {
    #[cfg(test)]
    pub(super) fn finding_only_those_in(folder: &std::path::Path) -> ToolSource {
        ToolSource::LoginShell(Arc::new(LoginEnvironment {
            shell: PathBuf::from("/bin/sh"),
            variables: HashMap::from([("PATH".to_owned(), folder.display().to_string())]),
            fallback_reason: None,
        }))
    }

    /// `gh`, installed and able to read.
    pub(super) async fn gh(self) -> Result<InstalledTool, ServiceReadFailure> {
        self.tools().await?.gh().ok_or(ServiceReadFailure::NotRun)
    }

    pub(super) async fn tools(self) -> Result<InstalledTools, ServiceReadFailure> {
        match self {
            ToolSource::LoginShell(environment) => {
                blocking(|| InstalledTools::find(environment)).await
            }
            ToolSource::StandIn(stand_in) => Ok(InstalledTools {
                stand_in: Some(stand_in),
                ..InstalledTools::default()
            }),
        }
    }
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
        let gh = ToolProgram::find(ServiceIntegration::GitHub, environment.clone());
        let circleci = ToolProgram::find(ServiceIntegration::CircleCi, environment);
        InstalledTools {
            gh,
            circleci: circleci.map(|tool| {
                let real = tool.executable.canonicalize();
                let real = real.unwrap_or_else(|_| tool.executable.clone());
                (tool, real)
            }),
            can_read_runs: HashMap::new(),
            stand_in: None,
        }
    }

    /// `found` in place of these; whether any tool in use is another. A version
    /// too old is asked for again, as a shim is upgraded behind one path.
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
        self.can_read_runs.retain(|_, can_read| *can_read);
        is_other && self.stand_in.is_none()
    }

    /// `None` hands back to the tools last found.
    pub(super) fn stand_in(&mut self, stand_in: Option<Arc<ServiceStandIn>>) {
        self.stand_in = stand_in;
    }

    pub(super) fn are_stood_in_for(&self) -> bool {
        self.stand_in.is_some()
    }

    pub(super) fn gh(&self) -> Option<InstalledTool> {
        self.stand_in_or(self.gh.as_ref())
    }

    pub(super) fn circleci(&self) -> Option<InstalledTool> {
        self.stand_in_or(self.circleci.as_ref().map(|(tool, _)| tool))
    }

    fn stand_in_or(&self, program: Option<&ToolProgram>) -> Option<InstalledTool> {
        match &self.stand_in {
            Some(stand_in) => Some(InstalledTool::StandIn(stand_in.clone())),
            None => program.cloned().map(InstalledTool::Program),
        }
    }

    pub(super) fn unchecked_circleci(&self) -> Option<(InstalledTool, RealExecutable)> {
        let (tool, real) = self.circleci.clone().filter(|_| self.stand_in.is_none())?;
        (!self.can_read_runs.contains_key(&real)).then_some((InstalledTool::Program(tool), real))
    }

    /// No until its version has said so.
    pub(super) fn can_read_ci_runs(&self) -> bool {
        if self.stand_in.is_some() {
            return true;
        }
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
        is_in_use && can_read && self.stand_in.is_none()
    }

    pub(super) fn for_project(&self, enabled: &[ServiceIntegration]) -> ProjectTools {
        let is_on = |integration| enabled.contains(&integration);
        ProjectTools {
            gh: self.gh().filter(|_| is_on(ServiceIntegration::GitHub)),
            circleci: self
                .circleci()
                .filter(|_| is_on(ServiceIntegration::CircleCi) && self.can_read_ci_runs()),
        }
    }
}
