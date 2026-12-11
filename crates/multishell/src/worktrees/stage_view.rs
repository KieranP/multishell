//! What the detail area shows of a worktree mid-stage: the step, what follows
//! it, and Cancel for a hook; once failed, what the hook or git said and
//! Dismiss. See Docs/design/hooks.md.

use std::path::Path;

use gpui::{AnyElement, SharedString, div, prelude::*, px};

use super::stages::{self, Stage, StageFailure, WorktreeStage};
use crate::components::block_button::{BlockButtonColors, block_button};
use crate::components::state_dot::{StateDotKind, state_dot};
use crate::metrics::PLACEHOLDER_FOOTER_GAP;
use crate::terminal::MONOSPACED_FAMILY;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

// Fixed, as the no-tabs placeholder's are.
const TITLE_SIZE: f32 = 15.0;
const DETAIL_SIZE: f32 = 13.0;
const OUTPUT_SIZE: f32 = 12.0;
const DOT_SIZE: f32 = 14.0;
const PADDING: f32 = 48.0;
const LINE_GAP: f32 = 10.0;
const TEXT_MAX_WIDTH: f32 = 520.0;
const OUTPUT_MAX_HEIGHT: f32 = 320.0;
const OUTPUT_PADDING: f32 = 10.0;
const OUTPUT_CORNER_RADIUS: f32 = 6.0;

/// The step's heading and the line under it.
pub(crate) fn stage_wording(stage: &WorktreeStage) -> (String, String) {
    if let Some(failure) = &stage.failure {
        return match failure {
            StageFailure::FilesNotPlaced { .. } => (
                match stage.stage {
                    Stage::LinkingFiles => t!("step-files-not-linked"),
                    _ => t!("step-files-not-copied"),
                },
                // Not "the hook did not run": a project may list files and have no hook.
                t!("step-files-failed-detail"),
            ),
            StageFailure::PostCreateHook { did_finish, .. } => (
                if *did_finish {
                    t!("step-post-create-hook-failed")
                } else {
                    t!("step-post-create-hook-timed-out")
                },
                t!("step-post-create-failed-detail"),
            ),
            StageFailure::PreDeleteHook { did_finish, .. } => (
                if *did_finish {
                    t!("step-pre-delete-hook-refused")
                } else {
                    t!("step-pre-delete-hook-timed-out")
                },
                t!("step-pre-delete-failed-detail"),
            ),
            StageFailure::NotRemoved { .. } => (
                t!("step-worktree-not-removed"),
                t!("step-removal-failed-detail"),
            ),
        };
    }
    match stage.stage {
        Stage::PreCreateHook => (t!("step-pre-create-hook"), t!("step-creation-detail")),
        Stage::AddingWorktree => (t!("step-adding-worktree"), t!("step-creation-detail")),
        Stage::LinkingFiles => (t!("step-linking-files"), t!("step-creation-detail")),
        Stage::CopyingFiles => (t!("step-copying-files"), t!("step-creation-detail")),
        Stage::PostCreateHook => (t!("step-post-create-hook"), t!("step-creation-detail")),
        Stage::PreDeleteHook => (t!("step-pre-delete-hook"), t!("step-pre-delete-detail")),
        Stage::RemovingWorktree {
            moves_to_trash: true,
        } => (t!("step-removing-worktree"), t!("step-removal-detail")),
        Stage::RemovingWorktree {
            moves_to_trash: false,
        } => (t!("step-deleting-worktree"), t!("step-deletion-detail")),
        Stage::PostDeleteHook => (t!("step-post-delete-hook"), t!("step-after-removal-detail")),
        Stage::DeletingBranch => (t!("step-deleting-branch"), t!("step-after-removal-detail")),
    }
}

/// A hook can be stopped; git's own steps run to their end.
fn is_cancellable(stage: &WorktreeStage) -> bool {
    stage.failure.is_none()
        && matches!(
            stage.stage,
            Stage::PreCreateHook
                | Stage::LinkingFiles
                | Stage::CopyingFiles
                | Stage::PostCreateHook
                | Stage::PreDeleteHook
                | Stage::PostDeleteHook
        )
}

pub(crate) fn stage_view(folder: &Path, stage: &WorktreeStage, theme: &Theme) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::Detail);
    let state_color = |key| theme.interface_color(key, InterfaceSection::States);
    let (title, detail) = stage_wording(stage);
    let dot = match stage.failure {
        Some(_) => state_dot(
            StateDotKind::Square,
            state_color(InterfaceColorKey::Failed),
            DOT_SIZE,
        ),
        None => state_dot(
            StateDotKind::OrbitingArc,
            state_color(InterfaceColorKey::Working),
            DOT_SIZE,
        ),
    };
    let colors = BlockButtonColors {
        background: color(InterfaceColorKey::BlockBackground),
        border: color(InterfaceColorKey::Border),
        text: color(InterfaceColorKey::TextSecondary),
        hovered_text: color(InterfaceColorKey::Text),
    };
    let key = folder.to_path_buf();
    let button = if stage.failure.is_some() {
        Some(
            block_button("dismiss-stage", t!("action-dismiss"), None, colors)
                .on_click(move |_, _, cx| stages::dismiss(&key, cx)),
        )
    } else if is_cancellable(stage) {
        Some(
            block_button("cancel-stage", t!("action-cancel"), None, colors)
                .on_click(move |_, _, cx| stages::cancel(&key, cx)),
        )
    } else {
        None
    };
    let said = stage
        .failure
        .as_ref()
        .map(|failure| failure.said().to_owned())
        .filter(|said| !said.is_empty());
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(LINE_GAP))
        .p(px(PADDING))
        .bg(color(InterfaceColorKey::Background))
        .child(dot)
        .child(
            div()
                .max_w(px(TEXT_MAX_WIDTH))
                .text_center()
                .text_size(px(TITLE_SIZE))
                .text_color(color(InterfaceColorKey::Text))
                .child(SharedString::from(title)),
        )
        .child(
            div()
                .max_w(px(TEXT_MAX_WIDTH))
                .text_center()
                .text_size(px(DETAIL_SIZE))
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(SharedString::from(detail)),
        )
        .when_some(said, |view, said| {
            view.child(
                div()
                    .id(SharedString::from(stage_output_id(folder)))
                    .max_w(px(TEXT_MAX_WIDTH))
                    .max_h(px(OUTPUT_MAX_HEIGHT))
                    .overflow_y_scroll()
                    .p(px(OUTPUT_PADDING))
                    .rounded(px(OUTPUT_CORNER_RADIUS))
                    .bg(color(InterfaceColorKey::BlockBackground))
                    .font_family(MONOSPACED_FAMILY)
                    .text_size(px(OUTPUT_SIZE))
                    .text_color(color(InterfaceColorKey::TextSecondary))
                    .child(SharedString::from(said)),
            )
        })
        .when_some(button, |view, button| {
            view.child(
                div()
                    .mt(px(PLACEHOLDER_FOOTER_GAP - LINE_GAP))
                    .child(button),
            )
        })
        .into_any_element()
}

fn stage_output_id(folder: &Path) -> String {
    format!("stage-output-{}", folder.display())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn stage(stage: Stage, failure: Option<StageFailure>) -> WorktreeStage {
        WorktreeStage::new(PathBuf::from("/code/widgets"), "feat", stage, failure)
    }

    #[test]
    fn a_file_list_that_failed_says_which_list_and_that_nothing_else_ran() {
        let failed = stage(
            Stage::LinkingFiles,
            Some(StageFailure::FilesNotPlaced {
                said: "node_modules: Permission denied".to_owned(),
            }),
        );
        assert_eq!(
            stage_wording(&failed).0,
            "Some files were not linked into the worktree"
        );
        assert!(stage_wording(&failed).1.contains("nothing else ran in it"));
        assert!(is_cancellable(&stage(Stage::CopyingFiles, None)));
    }

    #[test]
    fn a_running_hook_says_its_step_and_can_be_cancelled_and_gits_steps_cannot() {
        let hook = stage(Stage::PreDeleteHook, None);
        assert_eq!(
            stage_wording(&hook),
            (
                "Running the pre-delete hook…".to_owned(),
                "The worktree stays if the hook refuses.".to_owned()
            )
        );
        assert!(is_cancellable(&hook));
        assert!(!is_cancellable(&stage(Stage::AddingWorktree, None)));
    }

    #[test]
    fn a_hook_that_ran_out_of_time_says_it_did_not_finish() {
        let timed_out = stage(
            Stage::PostCreateHook,
            Some(StageFailure::PostCreateHook {
                did_finish: false,
                said: String::new(),
            }),
        );
        assert_eq!(
            stage_wording(&timed_out).0,
            "The post-create hook did not finish"
        );
        assert!(!is_cancellable(&timed_out));
    }
}
