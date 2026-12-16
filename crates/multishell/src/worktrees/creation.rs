//! A new worktree from the sheet or the helper: the pre-create hook, git's
//! add and a refresh, answered then; the post-create hook runs on in the
//! worktree's pane. See Docs/design/worktrees/creating-and-removing.md.

use std::path::{Path, PathBuf};

use gpui::{App, AsyncApp, Task};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::{SharedProjectSettings, WorktreeSettings};
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::on_disk::comparable_path;
use multishell_core::shared::listed_paths::listed_paths;
use multishell_daemon::worktrees::{
    FilePlacement, FilePlacing, FilesNotPlaced, HookFailure, PlacingFailure, StartPoint,
    WorktreeAddition,
};
use multishell_daemon::{Client, ClientError, RequestFailure, is_valid_branch_name};
use uuid::Uuid;

use super::hooks::{
    HookStage, HookWorktree, first_creation_stage, hook_outcome, hook_report, run_stage_hook,
};
use super::stages::{self, Stage, StageFailure};
use super::{display_name, refresh_project};
use crate::agent_launch::{self, FirstTab};
use crate::alert_words::{AlertWords, no_port_block, worktree_not_added};
use crate::alerts::outcome_or_newest_alert;
use crate::git_state::default_branch_of;
use crate::hosts::Hosts;
use crate::shared_settings::{ProjectJustRead, ProjectNotRead, read_project_now};
use crate::words::t;
use crate::workspace::alert_in_main_window;
use crate::workspace_state::{change, saved_workspace};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NewWorktree {
    pub(crate) project: ProjectId,
    /// As typed: the project's branch prefix goes in front of a new branch.
    pub(crate) branch: String,
    pub(crate) creates_branch: bool,
    /// `None` starts a new branch where the sheet would first suggest.
    pub(crate) start_point: Option<String>,
    pub(crate) selects: bool,
    pub(crate) first_tab: FirstTab,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CreationFailure {
    NoProject,
    InvalidBranchName(String),
    /// Another create or a removal holds the path.
    Busy,
    /// The pre-create hook or git's add was stopped, the user's own doing.
    Stopped,
    /// For an alert, with what the hook or git said.
    Refused {
        title: String,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CreatedWorktree {
    pub(crate) id: WorktreeId,
    /// What handing it over alerted, shown nowhere: its asker shows or answers it.
    pub(crate) alert: Option<AlertWords>,
}

/// The branch a create makes and the folder it goes in, as the sheet shows
/// them before git is asked.
pub(crate) fn planned_worktree(
    project: &Project,
    defaults: &WorktreeSettings,
    typed: &str,
    creates_branch: bool,
    home: Option<&Path>,
) -> (String, PathBuf) {
    let settings = project.settings.effective_worktree_settings(defaults);
    let branch = if creates_branch {
        settings.qualified_branch(typed)
    } else {
        typed.trim().to_owned()
    };
    let folder = settings.worktree_path(&branch, &project.name(), project.folder(), home);
    (branch, folder)
}

/// Its id once git has made it and the list has it, its setup running on.
/// `claimed` hears the folder, which the file read now may have moved.
pub(crate) fn create_worktree(
    order: NewWorktree,
    claimed: impl FnOnce(&Path, &mut App) + 'static,
    stopped_by: impl Future<Output = ()> + 'static,
    cx: &mut App,
) -> Task<Result<CreatedWorktree, CreationFailure>> {
    let Some(client) = saved_workspace(cx)
        .and_then(|workspace| workspace.project(&order.project))
        .and_then(|project| Hosts::client(project.host.as_deref(), cx))
    else {
        return Task::ready(Err(CreationFailure::NoProject));
    };
    cx.spawn(async move |cx| {
        let mut stopped_by = Box::pin(stopped_by);
        let read = tokio::select! {
            read = read_project_now(&order.project, &client, cx) => read,
            () = &mut stopped_by => return Err(CreationFailure::Stopped),
        };
        let project = read?;
        let creation = cx.update(|cx| {
            let creation = Creation::claim(order, project, client, cx)?;
            claimed(&creation.folder, cx);
            Ok::<_, CreationFailure>(creation)
        })?;
        let folder = creation.folder.clone();
        let stopping = cx.spawn(async move |cx| {
            stopped_by.await;
            cx.update(|cx| stages::cancel(&folder, cx));
        });
        let created = creation.run(cx).await;
        drop(stopping);
        created
    })
}

impl From<ProjectNotRead> for CreationFailure {
    fn from(failure: ProjectNotRead) -> CreationFailure {
        match failure {
            ProjectNotRead::ProjectGone => CreationFailure::NoProject,
            ProjectNotRead::FileUnread { problem } => CreationFailure::Refused {
                title: t!("error-worktree-not-created"),
                message: problem,
            },
        }
    }
}

struct Creation {
    order: NewWorktree,
    /// As it was when the folder was claimed.
    project: ProjectJustRead,
    branch: String,
    folder: PathBuf,
    client: Client,
}

impl Creation {
    /// Plans the worktree and takes its folder, so no other create or removal can.
    fn claim(
        order: NewWorktree,
        project: ProjectJustRead,
        client: Client,
        cx: &mut App,
    ) -> Result<Creation, CreationFailure> {
        let workspace = saved_workspace(cx).ok_or(CreationFailure::NoProject)?;
        let (branch, folder) = planned_worktree(
            &project.in_force,
            &workspace.worktree_defaults,
            &order.branch,
            order.creates_branch,
            client.home(),
        );
        if stages::is_removal_running_at(&folder, cx) {
            return Err(CreationFailure::Refused {
                title: t!("error-removal-still-running-title"),
                message: t!(
                    "error-removal-still-running",
                    path = folder.display().to_string()
                ),
            });
        }
        if !is_valid_branch_name(&branch) {
            return Err(CreationFailure::InvalidBranchName(branch));
        }
        // Claimed, a listed path's row would show a create git is bound to refuse.
        let worktrees: Vec<&Worktree> = workspace.worktrees_of(&order.project).collect();
        if let Some(listed) = listed_at(&worktrees, &folder) {
            return Err(CreationFailure::Refused {
                title: t!("error-worktree-not-created"),
                message: t!(
                    "error-worktree-path-listed",
                    path = listed.display().to_string()
                ),
            });
        }
        let first = first_creation_stage(&project.in_force);
        if !stages::begin(&folder, &order.project, &branch, first, cx) {
            return Err(CreationFailure::Busy);
        }
        if order.selects {
            stages::show_creation(Some(&folder), cx);
        }
        Ok(Creation {
            order,
            project,
            branch,
            folder,
            client,
        })
    }

    async fn run(self, cx: &mut AsyncApp) -> Result<CreatedWorktree, CreationFailure> {
        let added = self.add(cx).await;
        if added.is_err() {
            cx.update(|cx| stages::end(&self.folder, cx));
        }
        let id = added?;
        let read = read_project_now(&self.order.project, &self.client, cx).await;
        let is_ready = read.as_ref().is_ok_and(|project| !has_setup(project));
        let (alert, port) = cx.update(|cx| {
            let handed_over = outcome_or_newest_alert(|cx| self.hand_over(&id, is_ready, cx), cx);
            let port = saved_workspace(cx).and_then(|workspace| workspace.port_of(&id));
            (missing_port(&id, cx).or(handed_over.err()), port)
        });
        let created = CreatedWorktree {
            id: id.clone(),
            alert,
        };
        if is_ready {
            return Ok(created);
        }
        let worktree = HookWorktree {
            folder: id.clone(),
            branch: self.branch.clone(),
            port,
        };
        let (project, client) = (self.order.project, self.client);
        cx.spawn(async move |cx| {
            if place_listed_files(read, &id, &client, cx).await {
                run_post_create_hook(&project, &worktree, &id, &client, cx).await;
            }
        })
        .detach();
        Ok(created)
    }

    /// The first tab of a worktree that needs no setup opens here, so its asker
    /// hears what that alerts; another's waits for the setup to end.
    fn hand_over(&self, id: &WorktreeId, is_ready: bool, cx: &mut App) {
        agent_launch::expect_first_tab(id, self.order.first_tab.clone(), cx);
        if self.order.selects {
            change(cx, |store| store.select_worktree(Some(id)));
            stages::show_creation(None, cx);
        }
        if is_ready {
            stages::end(id, cx);
            agent_launch::open_held_back_tab(id, cx);
        }
    }

    /// Up to the refresh that lists it, its stage moved to the id git gave it.
    async fn add(&self, cx: &mut AsyncApp) -> Result<WorktreeId, CreationFailure> {
        if self.order.creates_branch {
            let project = self.project.in_force.folder().to_path_buf();
            let blocking = self
                .client
                .blocking_branch(project, self.branch.clone())
                .await;
            if let Ok(Some(existing)) = blocking {
                return Err(CreationFailure::Refused {
                    title: t!("error-worktree-not-created"),
                    message: branch_taken_message(&self.branch, &existing),
                });
            }
        }
        let start_point = match self.order.creates_branch {
            true => Some(self.start_point(cx).await?),
            false => None,
        };
        if cx.update(|cx| stages::is_stopped(&self.folder, cx)) {
            return Err(CreationFailure::Stopped);
        }
        let worktree = HookWorktree {
            folder: self.folder.clone(),
            branch: self.branch.clone(),
            port: None,
        };
        let pre_create = run_stage_hook(
            HookStage::PreCreate,
            &self.order.project,
            &worktree,
            &self.folder,
            &self.client,
            cx,
        )
        .await;
        match pre_create {
            Ok(()) => {}
            Err(HookFailure::Stopped) => return Err(CreationFailure::Stopped),
            Err(failure) => {
                return Err(CreationFailure::Refused {
                    title: t!("error-pre-create-hook", outcome = hook_outcome(&failure)),
                    message: hook_report(&failure),
                });
            }
        }
        // The project may have gone, or its file changed, while the hook ran.
        let project_id = self.order.project.clone();
        let now = read_project_now(&project_id, &self.client, cx).await?;
        if cx.update(|cx| stages::is_stopped(&self.folder, cx)) {
            return Err(CreationFailure::Stopped);
        }
        if is_folder_taken_back(&self.project, &now) {
            return Err(CreationFailure::Refused {
                title: t!("error-worktree-not-created"),
                message: t!(
                    "error-worktree-directory-changed",
                    file = SharedProjectSettings::FILE_NAME
                ),
            });
        }
        let operation = Uuid::new_v4();
        cx.update(|cx| stages::advance(&self.folder, Stage::AddingWorktree, Some(operation), cx));
        let addition = WorktreeAddition {
            project: now.in_force.folder().to_path_buf(),
            folder: self.folder.clone(),
            branch: self.branch.clone(),
            start_point,
        };
        match self.client.add_worktree(operation, addition).await {
            Ok(()) => {}
            Err(ClientError::Refused(RequestFailure::Stopped)) => {
                return Err(CreationFailure::Stopped);
            }
            Err(error) => return Err(self.not_added(&error)),
        }
        cx.update(|cx| refresh_project(project_id.clone(), cx))
            .await;
        if !cx.update(|cx| is_project_listed(&project_id, cx)) {
            return Err(CreationFailure::NoProject);
        }
        let listed = cx.update(|cx| listed_on_branch(&project_id, &self.branch, &self.folder, cx));
        let Some(id) = listed else {
            return Err(CreationFailure::Refused {
                title: t!("error-worktree-not-created"),
                message: t!(
                    "error-worktree-not-listed",
                    path = self.folder.display().to_string()
                ),
            });
        };
        cx.update(|cx| stages::rekey(&self.folder, &id, cx));
        Ok(id)
    }

    /// Asks git only where nothing was picked, or before the first branch scan.
    async fn start_point(&self, cx: &mut AsyncApp) -> Result<StartPoint, CreationFailure> {
        let picked = self.order.start_point.clone();
        let scanned = cx.update(|cx| {
            default_branch_of(&self.order.project, cx).map(|branch| branch.short_name.clone())
        });
        if let (Some(picked), Some(scanned)) = (&picked, &scanned) {
            return Ok(start_point(picked.clone(), Some(scanned)));
        }
        let project = &self.project.in_force;
        let override_name = project.settings.default_branch.clone();
        let reading = self
            .client
            .new_worktree_branches(project.folder().to_path_buf(), override_name);
        let read = reading.await.map_err(|error| self.not_added(&error))?;
        let name = picked.unwrap_or(read.suggested_base);
        Ok(start_point(name, read.default_branch.as_deref()))
    }

    fn not_added(&self, error: &ClientError) -> CreationFailure {
        let host = self.project.in_force.host.as_deref();
        let AlertWords { title, message } = worktree_not_added(error, host);
        CreationFailure::Refused { title, message }
    }
}

/// The default branch is the only start git may track; see
/// Docs/design/services/branch-matching.md.
fn start_point(name: String, default_branch: Option<&str>) -> StartPoint {
    if default_branch == Some(name.as_str()) {
        StartPoint::DefaultBranch(name)
    } else {
        StartPoint::Named(name)
    }
}

/// Whether the folder came from the project's file and no longer does: the file
/// edited, its answer withdrawn, or a link now leading out of the checkout.
fn is_folder_taken_back(claimed: &ProjectJustRead, now: &ProjectJustRead) -> bool {
    let directory = &claimed.in_force.settings.worktree_directory;
    claimed.own.worktree_directory.is_none()
        && directory.is_some()
        && *directory != now.in_force.settings.worktree_directory
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileList {
    placement: FilePlacement,
    text: String,
    is_the_repositorys: bool,
}

fn is_project_listed(project: &ProjectId, cx: &App) -> bool {
    saved_workspace(cx).is_some_and(|workspace| workspace.project(project).is_some())
}

/// The project's file lists in the order they are placed, blank ones left out.
fn file_lists(project: &ProjectJustRead) -> Vec<FileList> {
    let (own, in_force) = (&project.own, &project.in_force.settings);
    [
        (
            FilePlacement::Link,
            &in_force.linked_paths,
            &own.linked_paths,
        ),
        (
            FilePlacement::Copy,
            &in_force.copied_paths,
            &own.copied_paths,
        ),
    ]
    .into_iter()
    .filter(|(_, text, _)| !listed_paths(text).is_empty())
    .map(|(placement, text, own)| FileList {
        placement,
        text: text.clone(),
        is_the_repositorys: own.is_empty(),
    })
    .collect()
}

fn missing_port(worktree: &WorktreeId, cx: &App) -> Option<AlertWords> {
    let workspace = saved_workspace(cx)?;
    let created = workspace.worktree(worktree)?;
    let has_port = workspace.port_of(worktree).is_some();
    (!has_port).then(|| no_port_block(&display_name(workspace, created)))
}

/// Whether a created worktree has files to place or a hook to run before its
/// first tab opens.
fn has_setup(project: &ProjectJustRead) -> bool {
    let hook = &project.in_force.settings.post_create_hook;
    !file_lists(project).is_empty() || !hook.trim().is_empty()
}

/// Places each list in its own stage; `false` where one failed or was stopped,
/// ending the setup. Entries naming somewhere else are said once, in a failure.
async fn place_listed_files(
    project: Result<ProjectJustRead, ProjectNotRead>,
    worktree: &WorktreeId,
    client: &Client,
    cx: &mut AsyncApp,
) -> bool {
    let project = match project {
        Ok(project) => project,
        Err(ProjectNotRead::ProjectGone) => return true,
        Err(ProjectNotRead::FileUnread { problem }) => {
            let failure = StageFailure::FilesNotPlaced { said: problem };
            cx.update(|cx| stages::fail(worktree, failure, cx));
            return false;
        }
    };
    let mut skipped = Vec::new();
    for list in file_lists(&project) {
        if cx.update(|cx| stages::is_stopped(worktree, cx)) {
            break;
        }
        let operation = Uuid::new_v4();
        let stage = match list.placement {
            FilePlacement::Link => Stage::LinkingFiles,
            FilePlacement::Copy => Stage::CopyingFiles,
        };
        cx.update(|cx| stages::advance(worktree, stage, Some(operation), cx));
        let placing = FilePlacing {
            repository: project.in_force.folder().to_path_buf(),
            worktree: worktree.clone(),
            placement: list.placement,
            list: list.text,
            is_repository_list: list.is_the_repositorys,
        };
        let failure = match client.place_files(operation, placing).await {
            Ok(more) => {
                skipped.extend(more);
                continue;
            }
            Err(ClientError::Refused(RequestFailure::Files(not_placed))) => {
                skipped.extend(not_placed.skipped.iter().cloned());
                if not_placed.was_stopped && not_placed.failures.is_empty() {
                    break;
                }
                files_not_placed_message(&not_placed, &skipped)
            }
            Err(error) => {
                alert_skipped(&skipped, cx);
                error.to_string()
            }
        };
        cx.update(|cx| stages::fail(worktree, StageFailure::FilesNotPlaced { said: failure }, cx));
        return false;
    }
    alert_skipped(&skipped, cx);
    if cx.update(|cx| stages::is_stopped(worktree, cx)) {
        cx.update(|cx| {
            stages::end(worktree, cx);
            agent_launch::open_held_back_tab(worktree, cx);
        });
        return false;
    }
    true
}

/// Each path with the system's words, then the entries skipped, if any.
fn files_not_placed_message(not_placed: &FilesNotPlaced, skipped: &[String]) -> String {
    let paths = not_placed
        .failures
        .iter()
        .map(|failure| format!("{}: {}", failure.path, placing_failure(&failure.cause)))
        .collect::<Vec<_>>()
        .join("\n");
    std::iter::once(paths)
        .chain(skipped_message(skipped))
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn placing_failure(cause: &PlacingFailure) -> String {
    match cause {
        PlacingFailure::LeadsOutside => t!("error-listed-file-leads-outside"),
        PlacingFailure::System(said) => said.clone(),
    }
}

/// What an entry must be, and the entries that were not; none for none.
fn skipped_message(skipped: &[String]) -> Option<String> {
    if skipped.is_empty() {
        return None;
    }
    let entries: Vec<String> = skipped.iter().map(|entry| format!("• {entry}")).collect();
    Some(format!(
        "{}\n\n{}",
        t!("error-files-skipped-message"),
        entries.join("\n")
    ))
}

/// Said and gone past: an entry of the user's own naming elsewhere is a typo
/// worth a word, not worth their post-create hook.
fn alert_skipped(skipped: &[String], cx: &mut AsyncApp) {
    if let Some(message) = skipped_message(skipped) {
        cx.update(|cx| alert_in_main_window(&t!("error-files-skipped-title"), &message, cx));
    }
}

/// Ended where it ran, failed where it failed: its failure shows on the pane.
async fn run_post_create_hook(
    project: &ProjectId,
    worktree: &HookWorktree,
    id: &WorktreeId,
    client: &Client,
    cx: &mut AsyncApp,
) {
    let hooked = run_stage_hook(HookStage::PostCreate, project, worktree, id, client, cx).await;
    cx.update(|cx| match hooked {
        Ok(()) | Err(HookFailure::Stopped) => {
            stages::end(id, cx);
            agent_launch::open_held_back_tab(id, cx);
        }
        Err(failure) => stages::fail(
            id,
            StageFailure::PostCreateHook {
                did_finish: !matches!(failure, HookFailure::TimedOut { .. }),
                said: hook_report(&failure),
            },
            cx,
        ),
    });
}

fn listed_on_branch(project: &Path, branch: &str, folder: &Path, cx: &App) -> Option<WorktreeId> {
    let workspace = saved_workspace(cx)?;
    let worktrees: Vec<&Worktree> = workspace.worktrees_of(project).collect();
    new_worktree_among(&worktrees, branch, folder)
}

/// By branch first, as git may spell the path otherwise through a symlink;
/// by folder for a tag or commit checked out detached.
fn new_worktree_among(worktrees: &[&Worktree], branch: &str, folder: &Path) -> Option<WorktreeId> {
    worktrees
        .iter()
        .find(|worktree| worktree.branch.as_deref() == Some(branch))
        .map(|worktree| worktree.id().clone())
        .or_else(|| listed_at(worktrees, folder))
}

/// Links resolved where the folder is gone: a removal running keeps its row,
/// and a create there would take its entry and port block.
fn listed_at(worktrees: &[&Worktree], folder: &Path) -> Option<WorktreeId> {
    let folder = comparable_path(folder);
    worktrees
        .iter()
        .find(|worktree| comparable_path(worktree.id()) == folder)
        .map(|worktree| worktree.id().clone())
}

/// As Swift worded it: the name itself, or one git keeps as a folder of the other.
fn branch_taken_message(branch: &str, existing: &str) -> String {
    if existing.to_lowercase() == branch.to_lowercase() {
        t!("branch-name-exists", branch = existing.to_owned())
    } else {
        t!(
            "branch-name-clashes",
            branch = branch.to_owned(),
            existing = existing.to_owned()
        )
    }
}

#[cfg(test)]
mod tests {
    use multishell_core::model::settings::ProjectSettings;
    use multishell_daemon::worktrees::PathNotPlaced;

    use super::*;

    fn read(own: ProjectSettings, in_force: ProjectSettings) -> ProjectJustRead {
        let mut project = Project::new(Path::new("/repos/widgets"));
        project.settings = in_force;
        ProjectJustRead {
            in_force: project,
            own,
        }
    }

    fn settings(set: impl FnOnce(&mut ProjectSettings)) -> ProjectSettings {
        let mut settings = ProjectSettings::default();
        set(&mut settings);
        settings
    }

    #[test]
    fn only_the_default_branch_by_the_name_it_is_measured_by_starts_a_branch_that_may_track_it() {
        let start = |name: &str| start_point(name.to_owned(), Some("origin/main"));

        assert_eq!(
            start("origin/main"),
            StartPoint::DefaultBranch("origin/main".to_owned())
        );
        for other in ["main", "origin/release", "upstream/main"] {
            assert_eq!(start(other), StartPoint::Named(other.to_owned()));
        }
        assert_eq!(
            start_point("HEAD".to_owned(), None),
            StartPoint::Named("HEAD".to_owned())
        );
    }

    #[test]
    fn the_linked_list_is_placed_before_the_copied_one_and_a_list_of_comments_is_none() {
        let placed = |linked: &str| -> Vec<(FilePlacement, String)> {
            let own = settings(|it| {
                it.linked_paths = linked.to_owned();
                it.copied_paths = ".env".to_owned();
            });
            file_lists(&read(own.clone(), own))
                .into_iter()
                .map(|it| (it.placement, it.text))
                .collect()
        };

        assert_eq!(
            placed("# shared\n\n"),
            [(FilePlacement::Copy, ".env".to_owned())]
        );
        assert_eq!(
            placed("node_modules"),
            [
                (FilePlacement::Link, "node_modules".to_owned()),
                (FilePlacement::Copy, ".env".to_owned())
            ]
        );
    }

    #[test]
    fn only_a_list_the_user_left_empty_is_the_repositorys() {
        let own = settings(|it| it.copied_paths = ".env".to_owned());
        let mut in_force = own.clone();
        in_force.linked_paths = "node_modules".to_owned();

        let lists: Vec<bool> = file_lists(&read(own, in_force))
            .iter()
            .map(|it| it.is_the_repositorys)
            .collect();

        assert_eq!(lists, [true, false]);
    }

    #[test]
    fn a_folder_is_taken_back_only_where_the_file_gave_it_and_gives_another_or_none_now() {
        let directory = |it: Option<&str>| {
            settings(|settings| settings.worktree_directory = it.map(str::to_owned))
        };
        let files = |it| read(directory(None), directory(it));
        let own = read(directory(Some("trees")), directory(Some("trees")));

        assert!(is_folder_taken_back(&files(Some("trees")), &files(None)));
        assert!(is_folder_taken_back(
            &files(Some("trees")),
            &files(Some("other"))
        ));
        assert!(!is_folder_taken_back(
            &files(Some("trees")),
            &files(Some("trees"))
        ));
        assert!(!is_folder_taken_back(&files(None), &files(Some("trees"))));
        assert!(!is_folder_taken_back(&own, &files(None)));
    }

    #[test]
    fn a_list_that_failed_names_each_path_with_its_cause_then_the_entries_skipped() {
        let not_placed = FilesNotPlaced {
            placement: FilePlacement::Copy,
            failures: vec![
                PathNotPlaced {
                    path: "node_modules".to_owned(),
                    cause: PlacingFailure::System("Permission denied".to_owned()),
                },
                PathNotPlaced {
                    path: "link/key".to_owned(),
                    cause: PlacingFailure::LeadsOutside,
                },
            ],
            skipped: Vec::new(),
            was_stopped: false,
        };

        assert_eq!(
            files_not_placed_message(&not_placed, &[]),
            "node_modules: Permission denied\n\
             link/key: It leads outside the repository or the worktree."
        );
        let message = files_not_placed_message(&not_placed, &["~/.aws".to_owned()]);
        assert!(message.contains("the worktree.\n\nAn entry is a path"));
        assert!(message.ends_with("placed:\n\n• ~/.aws"));
    }

    #[test]
    fn a_folder_already_listed_is_found_before_anything_runs() {
        let project = Path::new("/repos/widgets");
        let feat = Worktree::new(
            Path::new("/repos/widgets-worktrees/feat"),
            project.to_path_buf(),
            "a1".to_owned(),
        );

        assert_eq!(
            listed_at(&[&feat], Path::new("/repos/widgets-worktrees/feat")),
            Some(feat.id().clone())
        );
        assert_eq!(
            listed_at(&[&feat], Path::new("/repos/widgets-worktrees/other")),
            None
        );
    }

    #[test]
    fn a_row_whose_folder_is_gone_is_found_through_a_link_to_its_parent() {
        let directory = tempfile::tempdir().unwrap();
        let real = directory.path().canonicalize().unwrap().join("worktrees");
        std::fs::create_dir(&real).unwrap();
        let link = directory.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let removing = Worktree::new(
            &real.join("feat"),
            directory.path().to_path_buf(),
            "a1".to_owned(),
        );

        assert_eq!(
            listed_at(&[&removing], &link.join("feat")),
            Some(removing.id().clone())
        );
    }

    #[test]
    fn a_taken_branch_is_worded_as_the_name_itself_or_a_folder_clash() {
        assert_eq!(
            branch_taken_message("feat", "feat"),
            "A branch named feat already exists. Choose it as an existing branch, or pick another name."
        );
        assert_eq!(
            branch_taken_message("feat/tabs", "feat"),
            "git will not make feat/tabs beside the branch feat: it keeps one as a folder of the other."
        );
    }

    #[test]
    fn a_worktree_checked_out_detached_is_found_by_its_folder() {
        let project = Path::new("/repos/widgets");
        let main = Worktree::new(project, project.to_path_buf(), "a1".to_owned());
        let detached = Worktree::new(
            Path::new("/repos/widgets-worktrees/v1.0"),
            project.to_path_buf(),
            "b2".to_owned(),
        );

        let found = new_worktree_among(
            &[&main, &detached],
            "v1.0",
            Path::new("/repos/widgets-worktrees/v1.0"),
        );

        assert_eq!(found, Some(detached.id().clone()));
    }

    #[test]
    fn a_new_branch_takes_the_prefix_and_its_folder_is_named_for_it() {
        let mut project = Project::new(Path::new("/repos/widgets"));
        project.settings.branch_prefix = Some("kp/".to_owned());
        let defaults = WorktreeSettings {
            worktree_directory: "../{project}-worktrees".to_owned(),
            branch_prefix: String::new(),
        };

        let (branch, folder) = planned_worktree(&project, &defaults, " feat/tabs ", true, None);

        assert_eq!(branch, "kp/feat/tabs");
        assert_eq!(folder, Path::new("/repos/widgets-worktrees/kp-feat-tabs"));
        let (existing, _) = planned_worktree(&project, &defaults, "main", false, None);
        assert_eq!(existing, "main");
    }

    #[test]
    fn a_tilde_in_the_folder_setting_leads_to_the_home_on_the_project_s_host() {
        let mut project = Project::new(Path::new("/home/dev/code/widgets"));
        project.host = Some("build-box".to_owned());
        let defaults = WorktreeSettings {
            worktree_directory: "~/trees/{project}".to_owned(),
            branch_prefix: String::new(),
        };

        let (_, folder) = planned_worktree(
            &project,
            &defaults,
            "feat",
            true,
            Some(Path::new("/home/dev")),
        );

        assert_eq!(folder, Path::new("/home/dev/trees/widgets/feat"));
    }
}
