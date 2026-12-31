//! What the detail area shows of a worktree mid-stage: the step, what follows it, and Cancel for a
//! hook; once failed, what the hook or git said and Dismiss. See docs/design/hooks.md.

use multishell_core::model::settings::SharedProjectSettings;
use multishell_core::model::worktree::WorktreeId;
use multishell_daemon::worktrees::FilePlacement;
use multishell_ui::components::icon_glyph::icon_glyph;
use std::path::Path;

use gpui::{AnyElement, App, ElementId, SharedString, Window, div, prelude::*, px};
use multishell_ui::components::context_menu::ContextMenuColors;
use multishell_ui::components::placeholder::placeholder;
use multishell_ui::components::progress_spinner::progress_spinner;
use multishell_ui::components::system_button::{
    SystemButtonSize, SystemButtonStyle, system_button,
};
use multishell_ui::components::text_field::{TextField, TextFieldColors};
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::fonts::code_font;
use multishell_ui::icons::Icon;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::stages::{self, Stage, StageFailure, WorktreeStage};
use crate::words::t;

/// AppKit's large spinner.
const SPINNER_SIZE: f32 = 32.0;
const WARNING_SIZE: f32 = 34.0;
const FOOTER_GAP: f32 = 18.0;
const OUTPUT_TEXT_SIZE: f32 = 11.0;
/// GPUI's default would be about 18, too open for a hook's output.
const OUTPUT_LINE_HEIGHT: f32 = 14.0;
const OUTPUT_MAX_WIDTH: f32 = 520.0;
const OUTPUT_HEIGHT: f32 = 180.0;
const OUTPUT_PADDING: f32 = 10.0;
const OUTPUT_CORNER_RADIUS: f32 = 6.0;

/// The step's heading and the line under it.
pub(crate) fn stage_wording(stage: &WorktreeStage) -> (String, String) {
    if let Some(failure) = &stage.failure {
        return match failure {
            StageFailure::SharedSettingsNotRead { .. } => (
                t!(
                    "step-shared-settings-not-read",
                    file = SharedProjectSettings::FILE_NAME
                ),
                t!("step-files-failed-detail"),
            ),
            StageFailure::FilesNotPlaced { placement, .. } => (
                match placement {
                    FilePlacement::Link => t!("step-files-not-linked"),
                    FilePlacement::Copy => t!("step-files-not-copied"),
                },
                // Not "the hook did not run": a project may list files and have no hook.
                t!("step-files-failed-detail"),
            ),
            StageFailure::PostCreateHook { has_timed_out, .. } => (
                if *has_timed_out {
                    t!("step-post-create-hook-timed-out")
                } else {
                    t!("step-post-create-hook-failed")
                },
                t!("step-post-create-failed-detail"),
            ),
            StageFailure::PreDeleteHook { has_timed_out, .. } => (
                if *has_timed_out {
                    t!("step-pre-delete-hook-timed-out")
                } else {
                    t!("step-pre-delete-hook-refused")
                },
                t!("step-pre-delete-failed-detail"),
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

/// What the pane's Cancel does now, `None` where it has none. Adding a worktree is
/// stopped from the sheet, and git's part of a removal runs to its end.
fn cancel_help(stage: &WorktreeStage) -> Option<String> {
    if stage.failure.is_some() {
        return None;
    }
    match stage.stage {
        Stage::LinkingFiles | Stage::CopyingFiles => Some(t!("step-cancel-files-help")),
        Stage::PreCreateHook
        | Stage::PostCreateHook
        | Stage::PreDeleteHook
        | Stage::PostDeleteHook => Some(t!("step-cancel-hook-help")),
        Stage::AddingWorktree | Stage::RemovingWorktree { .. } | Stage::DeletingBranch => None,
    }
}

pub(crate) fn stage_view(
    folder: &WorktreeId,
    stage: &WorktreeStage,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::Detail);
    let (title, detail) = stage_wording(stage);
    let symbol = match stage.failure {
        Some(_) => icon_glyph(
            Icon::Warning,
            WARNING_SIZE,
            theme.interface_color(InterfaceColorKey::Failed, InterfaceSection::States),
        )
        .into_any_element(),
        None => progress_spinner(theme, SPINNER_SIZE),
    };
    let key = folder.clone();
    let button = if stage.failure.is_some() {
        let (size, prominent) = (SystemButtonSize::Regular, SystemButtonStyle::Prominent);
        let label = t!("action-dismiss");
        Some(
            system_button("dismiss-stage", label, None, size, prominent, theme, window)
                .on_click(move |_, _, cx| stages::dismiss(&key, cx)),
        )
    } else {
        cancel_help(stage).map(|help| {
            let (size, plain) = (SystemButtonSize::Regular, SystemButtonStyle::Plain);
            let label = t!("action-cancel");
            system_button("cancel-stage", label, None, size, plain, theme, window)
                .with_tooltip(help)
                .on_click(move |_, _, cx| stages::cancel(&key, cx))
        })
    };
    let said = stage
        .failure
        .as_ref()
        .map(StageFailure::said)
        .filter(|said| !said.is_empty())
        .map(|said| {
            let colors = TextFieldColors {
                text: color(InterfaceColorKey::Text),
                caret: color(InterfaceColorKey::Text),
                placeholder: color(InterfaceColorKey::TextTertiary),
                selection: theme.interface_color(
                    InterfaceColorKey::SelectionBackground,
                    InterfaceSection::FindBar,
                ),
                menu: ContextMenuColors::of(theme),
            };
            let key = ElementId::from(SharedString::from(stage_output_id(folder)));
            let output = window.use_keyed_state(key, cx, |window, cx| {
                TextField::selectable_text(said, colors, window, cx).filling_height()
            });
            output.update(cx, |output, cx| output.set_colors(colors, cx));
            output
        });
    placeholder(symbol, title, detail, theme)
        .when_some(said, |view, said| {
            view.child(
                div()
                    .mt(px(FOOTER_GAP))
                    .w_full()
                    .max_w(px(OUTPUT_MAX_WIDTH))
                    .h(px(OUTPUT_HEIGHT))
                    .min_h_0()
                    .p(px(OUTPUT_PADDING))
                    .rounded(px(OUTPUT_CORNER_RADIUS))
                    .bg(color(InterfaceColorKey::BlockBackground))
                    .font(code_font())
                    .text_size(px(OUTPUT_TEXT_SIZE))
                    .line_height(px(OUTPUT_LINE_HEIGHT))
                    .debug_selector(|| "stage-output".to_owned())
                    .child(said),
            )
        })
        .children(button.map(|button| button.mt(px(FOOTER_GAP))))
        .into_any_element()
}

fn stage_output_id(folder: &Path) -> String {
    format!("stage-output-{}", folder.display())
}

#[cfg(test)]
mod tests {
    use gpui::{VisualTestContext, size};
    use multishell_core::model::project::ProjectId;

    use super::*;

    fn stage(stage: Stage, failure: Option<StageFailure>) -> WorktreeStage {
        WorktreeStage::new(ProjectId::new("/code/widgets"), stage, failure)
    }

    #[test]
    fn a_file_list_that_failed_says_which_list_and_that_nothing_else_ran() {
        let failed = stage(
            Stage::LinkingFiles,
            Some(StageFailure::FilesNotPlaced {
                placement: FilePlacement::Link,
                said: "node_modules: Permission denied".to_owned(),
            }),
        );
        assert_eq!(
            stage_wording(&failed).0,
            "Some files were not linked into the worktree"
        );
        assert!(stage_wording(&failed).1.contains("nothing else ran in it"));
        let cancel = cancel_help(&stage(Stage::CopyingFiles, None));
        assert!(cancel.unwrap().starts_with("Ends the list once the file"));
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
        assert!(
            cancel_help(&hook)
                .unwrap()
                .starts_with("Ends the hook now.")
        );
        assert_eq!(cancel_help(&stage(Stage::AddingWorktree, None)), None);
    }

    /// The pane of a post-create hook that failed saying two lines, in the active window.
    fn failed_hooks_pane() -> (tempfile::TempDir, VisualTestContext) {
        let folder = WorktreeId::new("/repos/demo");
        let (state, mut store) = crate::workspace::tests::store_with_one_project();
        store.select_worktree(Some(&folder));
        let (mut cx, window) = crate::workspace::tests::window_over(store);
        cx.update(|cx| {
            stages::begin_for_test(&folder, &ProjectId::new(&folder), Stage::PostCreateHook, cx);
            let failure = StageFailure::PostCreateHook {
                has_timed_out: false,
                said: "npm: not found\nexit 127".to_owned(),
            };
            stages::fail_for_test(&folder, failure, cx);
        });
        window
            .update(&mut cx, |_, window, _| window.activate_window())
            .unwrap();
        let visual = VisualTestContext::from_window(window.into(), &cx);
        visual.run_until_parked();
        (state, visual)
    }

    #[test]
    fn a_failed_hook_is_titled_in_18_points_over_a_box_180_tall_and_a_system_button() {
        let (_state, mut visual) = failed_hooks_pane();
        let mut bounds = |selector| visual.debug_bounds(selector).unwrap();

        assert_eq!(bounds("placeholder-title").size.height, px(21.0));
        assert_eq!(bounds("stage-output").size, size(px(520.0), px(180.0)));
        assert_eq!(bounds("dismiss-stage").size.height, px(24.0));
        assert_eq!(
            bounds("dismiss-stage").top() - bounds("stage-output").bottom(),
            px(18.0)
        );
    }

    #[test]
    fn in_the_smallest_window_the_output_gives_way_and_dismiss_stays_in_view() {
        let (_state, mut visual) = failed_hooks_pane();
        let window = size(px(720.0), px(420.0));
        visual.simulate_resize(window);
        visual.run_until_parked();

        let output = visual.debug_bounds("stage-output").unwrap();
        let dismiss = visual.debug_bounds("dismiss-stage").unwrap();

        assert!(output.size.height < px(180.0), "{output:?}");
        assert!(output.size.height > px(60.0), "{output:?}");
        assert!(dismiss.bottom() < window.height, "{dismiss:?}");
    }

    #[test]
    fn a_failed_hooks_output_is_selected_and_copied_from_the_pane() {
        let (_state, mut visual) = failed_hooks_pane();
        visual.update(|_, cx| {
            crate::key_bindings::bind_text_field_for_test(cx);
        });
        let output = visual.debug_bounds("stage-output").unwrap();

        visual.simulate_click(output.center(), gpui::Modifiers::none());
        visual.simulate_keystrokes("secondary-a secondary-c");

        let copied = visual.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("npm: not found\nexit 127"));
    }

    #[test]
    fn a_hook_that_ran_out_of_time_says_it_did_not_finish() {
        let timed_out = stage(
            Stage::PostCreateHook,
            Some(StageFailure::PostCreateHook {
                has_timed_out: true,
                said: String::new(),
            }),
        );
        assert_eq!(
            stage_wording(&timed_out).0,
            "The post-create hook did not finish"
        );
        assert_eq!(cancel_help(&timed_out), None);
    }
}
