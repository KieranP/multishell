//! A new worktree from the sheet or the helper: the pre-create hook, git's
//! add and a refresh, answered then; the post-create hook runs on in the
//! worktree's pane. See Docs/design/worktrees/creating-and-removing.md.

use std::path::{Path, PathBuf};

use gpui::{App, AsyncApp, Task};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::WorktreeSettings;
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_core::on_disk::comparable_path;
use multishell_core::shared::listed_paths::listed_paths;
use multishell_daemon::worktrees::{
    FilePlacement, FilePlacing, FilesNotPlaced, HookFailure, StartPoint, WorktreeAddition,
};
use multishell_daemon::{
    Client, ClientError, DefaultBranchName, RequestFailure, is_valid_branch_name,
};
use uuid::Uuid;

use super::hooks::{HookStage, HookWorktree, first_creation_stage, hook_outcome, run_stage_hook};
use super::refresh_project;
use super::stages::{self, Stage, StageFailure};
use crate::agent_launch::{self, FirstTab};
use crate::git_state::default_branch_of;
use crate::hosts::Hosts;
use crate::words::t;
use crate::workspace::alert_in_main_window;
use crate::workspace_state::{change, saved_workspace};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NewWorktree {
    pub(crate) project: ProjectId,
    /// As typed: the project's branch prefix goes in front of a new branch.
    pub(crate) branch: String,
    pub(crate) creates_branch: bool,
    /// `None` starts a new branch at the default branch.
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

/// Its id once git has made it and the list has it; the post-create hook runs
/// on in the pane. `stopped_by` ending stops it as the sheet's Cancel does.
pub(crate) fn create_worktree(
    order: NewWorktree,
    stopped_by: impl Future<Output = ()> + 'static,
    cx: &mut App,
) -> Task<Result<WorktreeId, CreationFailure>> {
    let found = saved_workspace(cx).and_then(|workspace| {
        let project = workspace.project(&order.project)?.clone();
        let client = Hosts::client(project.host.as_deref(), cx)?;
        let planned = planned_worktree(
            &project,
            &workspace.worktree_defaults,
            &order.branch,
            order.creates_branch,
            client.home(),
        );
        Some((project, planned, client))
    });
    let Some((project, (branch, folder), client)) = found else {
        return Task::ready(Err(CreationFailure::NoProject));
    };
    if !is_valid_branch_name(&branch) {
        return Task::ready(Err(CreationFailure::InvalidBranchName(branch)));
    }
    // Claimed, a listed path's row would show a create git is bound to refuse.
    let listed = saved_workspace(cx).and_then(|workspace| {
        let worktrees: Vec<&Worktree> = workspace.worktrees_of(project.id()).collect();
        listed_at(&worktrees, &folder)
    });
    if let Some(listed) = listed {
        return Task::ready(Err(CreationFailure::Refused {
            title: t!("error-worktree-not-created"),
            message: t!(
                "error-worktree-path-listed",
                path = listed.display().to_string()
            ),
        }));
    }
    if !stages::begin(
        &folder,
        project.id(),
        &branch,
        first_creation_stage(&project),
        cx,
    ) {
        return Task::ready(Err(CreationFailure::Busy));
    }
    if order.selects {
        stages::show_creation(Some(&folder), cx);
    }
    let stopping = cx.spawn({
        let folder = folder.clone();
        async move |cx| {
            stopped_by.await;
            cx.update(|cx| stages::cancel(&folder, cx));
        }
    });
    let creation = Creation {
        order,
        project,
        branch,
        folder,
        client,
    };
    cx.spawn(async move |cx| {
        let created = creation.run(cx).await;
        drop(stopping);
        created
    })
}

struct Creation {
    order: NewWorktree,
    project: Project,
    branch: String,
    folder: PathBuf,
    client: Client,
}

impl Creation {
    async fn run(self, cx: &mut AsyncApp) -> Result<WorktreeId, CreationFailure> {
        let added = self.add(cx).await;
        if added.is_err() {
            cx.update(|cx| stages::end(&self.folder, cx));
        }
        let id = added?;
        let port = cx.update(|cx| {
            agent_launch::expect_first_tab(&id, self.order.first_tab.clone(), cx);
            if self.order.selects {
                change(cx, |store| store.select_worktree(Some(&id)));
                stages::show_creation(None, cx);
            }
            saved_workspace(cx).and_then(|workspace| workspace.port_of(&id))
        });
        let worktree = HookWorktree {
            folder: id.clone(),
            branch: self.branch.clone(),
            port,
        };
        let (project, client, hooked_id) = (self.project, self.client, id.clone());
        cx.spawn(async move |cx| {
            if place_listed_files(&project, &hooked_id, &client, cx).await {
                run_post_create_hook(&project, &worktree, &hooked_id, &client, cx).await;
            }
        })
        .detach();
        Ok(id)
    }

    /// Up to the refresh that lists it, its stage moved to the id git gave it.
    async fn add(&self, cx: &mut AsyncApp) -> Result<WorktreeId, CreationFailure> {
        if self.order.creates_branch {
            let project = self.project.folder().to_path_buf();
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
            &self.project,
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
                    message: failure.to_string(),
                });
            }
        }
        // The project may have gone while the hook ran.
        let project_id = self.project.id().clone();
        let is_still_added = cx.update(|cx| {
            saved_workspace(cx).is_some_and(|workspace| workspace.project(&project_id).is_some())
        });
        if !is_still_added {
            return Err(CreationFailure::NoProject);
        }
        if cx.update(|cx| stages::is_stopped(&self.folder, cx)) {
            return Err(CreationFailure::Stopped);
        }
        let operation = Uuid::new_v4();
        cx.update(|cx| stages::advance(&self.folder, Stage::AddingWorktree, Some(operation), cx));
        let start_point = cx.update(|cx| {
            start_point(
                self.order.start_point.as_deref(),
                default_branch_of(&project_id, cx),
                self.project.settings.default_branch.as_deref(),
            )
        });
        let addition = WorktreeAddition {
            project: self.project.folder().to_path_buf(),
            folder: self.folder.clone(),
            branch: self.branch.clone(),
            creates_branch: self.order.creates_branch,
            start_point,
        };
        match self.client.add_worktree(operation, addition).await {
            Ok(()) => {}
            Err(ClientError::Refused(RequestFailure::Stopped)) => {
                return Err(CreationFailure::Stopped);
            }
            Err(error) => {
                return Err(CreationFailure::Refused {
                    title: t!("error-worktree-not-created"),
                    message: error.to_string(),
                });
            }
        }
        cx.update(|cx| refresh_project(project_id.clone(), cx))
            .await;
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
}

/// The trunk picked by name starts as the default branch, the only start git may
/// track; see Docs/design/services/branch-matching.md.
fn start_point(
    picked: Option<&str>,
    trunk: Option<&DefaultBranchName>,
    override_name: Option<&str>,
) -> StartPoint {
    match picked {
        Some(name) if trunk.is_none_or(|trunk| name != trunk.short_name) => {
            StartPoint::Named(name.to_owned())
        }
        // A pick stands for itself: the setting may have changed since.
        _ => StartPoint::DefaultBranch {
            override_name: picked.or(override_name).map(str::to_owned),
        },
    }
}

/// The project's file lists in the order they are placed, blank ones left out.
pub(crate) fn file_lists(project: &Project) -> Vec<(FilePlacement, &str)> {
    let settings = &project.settings;
    [
        (FilePlacement::Link, settings.linked_paths.as_str()),
        (FilePlacement::Copy, settings.copied_paths.as_str()),
    ]
    .into_iter()
    .filter(|(_, list)| !listed_paths(list).is_empty())
    .collect()
}

/// Places each list in its own stage; `false` where one failed or was stopped,
/// ending the setup. Entries naming somewhere else are said once, in a failure.
async fn place_listed_files(
    project: &Project,
    worktree: &WorktreeId,
    client: &Client,
    cx: &mut AsyncApp,
) -> bool {
    let mut skipped = Vec::new();
    for (placement, list) in file_lists(project) {
        if cx.update(|cx| stages::is_stopped(worktree, cx)) {
            break;
        }
        let operation = Uuid::new_v4();
        let stage = match placement {
            FilePlacement::Link => Stage::LinkingFiles,
            FilePlacement::Copy => Stage::CopyingFiles,
        };
        cx.update(|cx| stages::advance(worktree, stage, Some(operation), cx));
        let placing = FilePlacing {
            repository: project.folder().to_path_buf(),
            worktree: worktree.clone(),
            placement,
            list: list.to_owned(),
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
        .map(|failure| format!("{}: {}", failure.path, failure.said))
        .collect::<Vec<_>>()
        .join("\n");
    std::iter::once(paths)
        .chain(skipped_message(skipped))
        .collect::<Vec<_>>()
        .join("\n\n")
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
    project: &Project,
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
                said: failure.to_string(),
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
    use super::*;

    #[test]
    fn the_trunks_remote_branch_picked_by_name_is_the_start_whatever_the_setting_says_since() {
        let trunk = DefaultBranchName {
            short_name: "origin/main".to_owned(),
            name_without_remote: "main".to_owned(),
        };
        let start = |picked| start_point(picked, Some(&trunk), Some("develop"));
        let default_branch = |name: &str| StartPoint::DefaultBranch {
            override_name: Some(name.to_owned()),
        };

        assert_eq!(start(None), default_branch("develop"));
        assert_eq!(start(Some("origin/main")), default_branch("origin/main"));
        for other in ["main", "origin/release", "upstream/main"] {
            assert_eq!(start(Some(other)), StartPoint::Named(other.to_owned()));
        }
        assert_eq!(
            start_point(Some("origin/main"), None, None),
            StartPoint::Named("origin/main".to_owned())
        );
    }

    #[test]
    fn the_linked_list_is_placed_before_the_copied_one_and_a_list_of_comments_is_none() {
        let mut project = Project::new(Path::new("/repos/widgets"));
        project.settings.linked_paths = "# shared\n\n".to_owned();
        project.settings.copied_paths = ".env".to_owned();
        assert_eq!(file_lists(&project), [(FilePlacement::Copy, ".env")]);

        project.settings.linked_paths = "node_modules".to_owned();
        assert_eq!(
            file_lists(&project),
            [
                (FilePlacement::Link, "node_modules"),
                (FilePlacement::Copy, ".env")
            ]
        );
    }

    #[test]
    fn a_list_that_failed_names_each_path_with_its_cause_then_the_entries_skipped() {
        let not_placed = FilesNotPlaced {
            placement: FilePlacement::Copy,
            failures: vec![multishell_daemon::worktrees::PathNotPlaced {
                path: "node_modules".to_owned(),
                said: "Permission denied".to_owned(),
            }],
            skipped: Vec::new(),
            was_stopped: false,
        };

        assert_eq!(
            files_not_placed_message(&not_placed, &[]),
            "node_modules: Permission denied"
        );
        let message = files_not_placed_message(&not_placed, &["~/.aws".to_owned()]);
        assert!(message.starts_with("node_modules: Permission denied\n\nAn entry is a path"));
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
