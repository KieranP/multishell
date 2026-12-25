//! What runs in a worktree git has just made, before its first tab opens: the files its project
//! lists are placed, then its post-create hook. See docs/design/worktrees/creating.md.

use gpui::AsyncApp;
use multishell_core::model::project::ProjectId;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::listed_paths::listed_paths;
use multishell_daemon::worktrees::{
    FilePlacement, FilePlacing, FilesNotPlaced, HookFailure, PlacingFailure,
};
use multishell_daemon::{Client, ClientError, RequestFailure};
use uuid::Uuid;

use super::hooks::{HookStage, HookWorktree, hook_report, run_stage_hook};
use super::stages::{self, Stage, StageFailure};
use crate::agent_launch;
use crate::alert_words::AlertWords;
use crate::alerts::alert_in_main_window;
use crate::shared_settings::{ProjectJustRead, ProjectNotRead};
use crate::words::t;

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileList {
    placement: FilePlacement,
    text: String,
    is_the_repositorys: bool,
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

/// Whether a created worktree has files to place or a hook to run before its
/// first tab opens.
pub(super) fn has_setup(project: &ProjectJustRead) -> bool {
    let hook = &project.in_force.settings.post_create_hook;
    !file_lists(project).is_empty() || !hook.trim().is_empty()
}

/// Places each list in its own stage; `false` where one failed or was stopped,
/// ending the setup. Entries naming somewhere else are said once, in a failure.
pub(super) async fn place_listed_files(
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
            worktree: worktree.to_path_buf(),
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
        let words = AlertWords::new(t!("error-files-skipped-title"), message);
        cx.update(|cx| alert_in_main_window(&words, cx));
    }
}

/// Ended where it ran, failed where it failed: its failure shows on the pane.
pub(super) async fn run_post_create_hook(
    project: &ProjectId,
    worktree: &HookWorktree,
    id: &WorktreeId,
    client: &Client,
    cx: &mut AsyncApp,
) {
    let hooked = run_stage_hook(HookStage::PostCreate, project, worktree, id, client, cx).await;
    cx.update(|cx| match hooked {
        Ok(()) | Err(HookFailure::Stopped { .. }) => {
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::project::Project;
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
    fn a_list_that_failed_names_each_path_with_its_cause_then_the_entries_skipped() {
        let not_placed = FilesNotPlaced {
            placement: FilePlacement::Copy,
            failures: vec![
                PathNotPlaced {
                    path: "node_modules".to_owned(),
                    cause: PlacingFailure::System("Permission denied.".to_owned()),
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
            "node_modules: Permission denied.\n\
             link/key: It leads outside the repository or the worktree."
        );
        let message = files_not_placed_message(&not_placed, &["~/.aws".to_owned()]);
        assert!(message.contains("the worktree.\n\nAn entry is a path"));
        assert!(message.ends_with("placed:\n\n• ~/.aws"));
    }
}
