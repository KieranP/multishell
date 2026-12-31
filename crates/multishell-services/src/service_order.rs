//! What the app asks to have read of the services, and what it hears back.

use std::path::PathBuf;

use multishell_core::model::settings::ServiceIntegration;
use multishell_core::shared::files_panel::ServicePage;

use super::checkouts::MachineFolder;
use super::readings::{CiPageReading, ProjectServices, PullRequestPageReading, ToolAbilities};

/// Every project the app shows, whichever machine it is on; each order
/// replaces the last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServiceOrder {
    pub projects: Vec<ServiceProject>,
    /// A window of the app is in front; behind another app nothing is read.
    pub is_frontmost: bool,
    pub panel: Option<ServicePanel>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServiceProject {
    pub place: MachineFolder,
    /// Those turned on in the project's own settings.
    pub integrations: Vec<ServiceIntegration>,
    pub worktrees: Vec<ServiceWorktree>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServiceWorktree {
    pub folder: PathBuf,
    pub branch: Option<String>,
    /// The sidebar draws its row, or it is selected.
    pub is_in_view: bool,
}

/// The files panel, on a worktree of one of the projects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServicePanel {
    pub worktree: PathBuf,
    /// The services' page it is open on, whose reads are its own.
    pub page: Option<ServicePage>,
    /// The ids of the CI page's earlier runs open on their workflows.
    pub opened_runs: Vec<String>,
}

/// Each only when it changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServiceEvent {
    /// Sent as they are found, before any project's first scan.
    Tools(ToolAbilities),
    /// Sent once a project's first scan is in, then on each change.
    Services {
        project: PathBuf,
        services: ProjectServices,
    },
    /// What the panel's pull request page read of a worktree.
    PullRequestPage {
        worktree: PathBuf,
        reading: PullRequestPageReading,
    },
    /// What the panel's CI page read of a worktree.
    CiPage {
        worktree: PathBuf,
        reading: CiPageReading,
    },
}
