//! The New Worktree sheet: a branch name, where its folder will go, and
//! Create, which stays up through the pre-create hook and git's add so its
//! Cancel can stop them. See Docs/design/worktrees/creating-and-removing.md.

use std::path::PathBuf;

use gpui::{
    App, Context, Entity, EventEmitter, Focusable, FontWeight, PromptLevel, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use multishell_core::model::project::ProjectId;
use multishell_daemon::is_valid_branch_name;

use super::creation::{CreationFailure, NewWorktree, create_worktree, planned_worktree};
use super::stage_view::stage_wording;
use super::stages;
use crate::appearance::Appearance;
use crate::components::block_button::{BlockButtonColors, block_button};
use crate::components::state_dot::{StateDotKind, state_dot};
use crate::components::text_field::{TextField, TextFieldColors, TextFieldEvent};
use crate::metrics::HAIRLINE_THICKNESS;
use crate::terminal::MONOSPACED_FAMILY;
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::words::t;
use crate::workspace_state::saved_workspace;

// Fixed, as Swift's sheet was.
const SHEET_WIDTH: f32 = 460.0;
const SHEET_PADDING: f32 = 20.0;
const SHEET_CORNER_RADIUS: f32 = 10.0;
const TITLE_SIZE: f32 = 15.0;
const TEXT_SIZE: f32 = 13.0;
const NOTE_SIZE: f32 = 12.0;
const LABEL_WIDTH: f32 = 72.0;
const ROW_GAP: f32 = 12.0;
const FIELD_HEIGHT: f32 = 24.0;
const FIELD_SIDE_PADDING: f32 = 6.0;
const FIELD_CORNER_RADIUS: f32 = 5.0;
const PROGRESS_DOT_SIZE: f32 = 10.0;

pub(crate) enum NewWorktreeSheetEvent {
    Closed,
}

pub(crate) struct NewWorktreeSheet {
    project: ProjectId,
    field: Entity<TextField>,
    typed: String,
    /// The folder of the create under way, which keeps the sheet up.
    creating: Option<PathBuf>,
    _events: Subscription,
}

impl EventEmitter<NewWorktreeSheetEvent> for NewWorktreeSheet {}

/// Whether Create may be pressed, and the note under the field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BranchCheck {
    pub(crate) can_create: bool,
    pub(crate) is_refused: bool,
}

pub(crate) fn branch_check(qualified: &str, typed: &str) -> BranchCheck {
    let is_blank = typed.trim().is_empty();
    let is_refused = !is_blank && !is_valid_branch_name(qualified);
    BranchCheck {
        can_create: !is_blank && !is_refused,
        is_refused,
    }
}

impl NewWorktreeSheet {
    pub(crate) fn new(
        project: ProjectId,
        window: &mut Window,
        cx: &mut Context<NewWorktreeSheet>,
    ) -> NewWorktreeSheet {
        let theme = cx.global::<Appearance>().theme;
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let colors = TextFieldColors {
            text: color(InterfaceColorKey::FieldText),
            placeholder: color(InterfaceColorKey::FieldTextSecondary),
            selection: color(InterfaceColorKey::SelectionBackground),
        };
        let field = cx.new(|cx| {
            TextField::new(colors, window, cx).with_placeholder(t!("sheet-branch-prompt").into())
        });
        window.focus(&field.focus_handle(cx), cx);
        let events = cx.subscribe_in(&field, window, |sheet, _, event, window, cx| {
            match event {
                TextFieldEvent::Changed(text) => sheet.typed = text.clone(),
                TextFieldEvent::Commit(_) => sheet.create(window, cx),
                TextFieldEvent::Cancel => sheet.cancel(cx),
            }
            cx.notify();
        });
        NewWorktreeSheet {
            project,
            field,
            typed: String::new(),
            creating: None,
            _events: events,
        }
    }

    fn planned(&self, cx: &App) -> Option<(String, PathBuf, String)> {
        let workspace = saved_workspace(cx)?;
        let project = workspace.project(&self.project)?;
        let (branch, folder) =
            planned_worktree(project, &workspace.worktree_defaults, &self.typed, true);
        Some((branch, folder, project.name()))
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<NewWorktreeSheet>) {
        let Some((branch, folder, _)) = self.planned(cx) else {
            return;
        };
        if self.creating.is_some() || !branch_check(&branch, &self.typed).can_create {
            return;
        }
        let order = NewWorktree {
            project: self.project.clone(),
            branch: self.typed.clone(),
            creates_branch: true,
            start_point: None,
            selects: true,
        };
        let creating = create_worktree(order, cx);
        self.creating = Some(folder);
        cx.spawn_in(window, async move |sheet, cx| {
            let created = creating.await;
            let _closed = sheet.update_in(cx, |sheet, window, cx| {
                sheet.creating = None;
                cx.emit(NewWorktreeSheetEvent::Closed);
                if let Err(failure) = created {
                    alert(failure, window, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Stops the pre-create hook or git's add, whichever runs.
    fn cancel(&mut self, cx: &mut Context<NewWorktreeSheet>) {
        match &self.creating {
            Some(folder) => stages::cancel(folder, cx),
            None => cx.emit(NewWorktreeSheetEvent::Closed),
        }
    }
}

fn alert(failure: CreationFailure, window: &mut Window, cx: &mut App) {
    let (title, message) = match failure {
        CreationFailure::Refused { title, message } => (title, message),
        CreationFailure::InvalidBranchName(name) => (
            t!("error-worktree-not-created"),
            t!("error-invalid-branch-name", name = name),
        ),
        CreationFailure::Busy => (t!("error-worktree-not-created"), t!("error-worktree-busy")),
        CreationFailure::NoProject | CreationFailure::Stopped => return,
    };
    let ok = t!("action-ok");
    drop(window.prompt(
        PromptLevel::Critical,
        &title,
        Some(&message),
        &[ok.as_str()],
        cx,
    ));
}

impl Render for NewWorktreeSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Appearance>().theme;
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let Some((branch, folder, project_name)) = self.planned(cx) else {
            return div();
        };
        let check = branch_check(&branch, &self.typed);
        let step = self
            .creating
            .as_ref()
            .and_then(|folder| stages::stage_of(folder, cx))
            .map(|stage| stage_wording(stage).0);
        let is_cancellable = self
            .creating
            .as_ref()
            .and_then(|folder| stages::stage_of(folder, cx))
            .is_some_and(|stage| stage.stage.is_cancellable_from_sheet());
        let label = |text: String| {
            div()
                .flex_none()
                .w(px(LABEL_WIDTH))
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(SharedString::from(text))
        };
        let field = div()
            .flex_1()
            .min_w_0()
            .h(px(FIELD_HEIGHT))
            .px(px(FIELD_SIDE_PADDING))
            .flex()
            .items_center()
            .rounded(px(FIELD_CORNER_RADIUS))
            .bg(color(InterfaceColorKey::FieldBackground))
            .border(px(HAIRLINE_THICKNESS))
            .border_color(color(InterfaceColorKey::FieldBorder))
            .font_family(MONOSPACED_FAMILY)
            .child(self.field.clone());
        let row = || div().flex().flex_row().items_center().gap(px(ROW_GAP));
        let colors = BlockButtonColors {
            background: color(InterfaceColorKey::FieldBackground),
            border: color(InterfaceColorKey::FieldBorder),
            text: color(InterfaceColorKey::TextSecondary),
            hovered_text: color(InterfaceColorKey::Text),
        };
        let cancel = block_button("sheet-cancel", t!("action-cancel"), None, colors)
            .when(self.creating.is_some() && !is_cancellable, |button| {
                button.opacity(0.5)
            })
            .on_click(cx.listener(|sheet, _, _, cx| sheet.cancel(cx)));
        let can_create = check.can_create && self.creating.is_none();
        let create = block_button("sheet-create", t!("sheet-create-worktree"), None, colors)
            .when(!can_create, |button| button.opacity(0.5))
            .on_click(cx.listener(|sheet, _, window, cx| sheet.create(window, cx)));
        let progress = step.map(|step| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .min_w_0()
                .text_size(px(NOTE_SIZE))
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(state_dot(
                    StateDotKind::OrbitingArc,
                    theme.interface_color(InterfaceColorKey::Working, InterfaceSection::States),
                    PROGRESS_DOT_SIZE,
                ))
                .child(div().truncate().child(SharedString::from(step)))
        });
        div()
            .w(px(SHEET_WIDTH))
            .p(px(SHEET_PADDING))
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .rounded(px(SHEET_CORNER_RADIUS))
            .bg(color(InterfaceColorKey::Background))
            .border(px(HAIRLINE_THICKNESS))
            .border_color(color(InterfaceColorKey::Border))
            .text_size(px(TEXT_SIZE))
            .text_color(color(InterfaceColorKey::Text))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_size(px(TITLE_SIZE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SharedString::from(t!("sheet-new-worktree"))),
                    )
                    .child(
                        div()
                            .text_size(px(NOTE_SIZE))
                            .text_color(color(InterfaceColorKey::TextSecondary))
                            .child(SharedString::from(t!(
                                "sheet-creates-from",
                                project = project_name
                            ))),
                    ),
            )
            .child(row().child(label(t!("sheet-branch"))).child(field))
            .when(check.is_refused, |sheet| {
                sheet.child(
                    div()
                        .pl(px(LABEL_WIDTH + ROW_GAP))
                        .text_size(px(NOTE_SIZE))
                        .text_color(
                            theme.interface_color(
                                InterfaceColorKey::Failed,
                                InterfaceSection::States,
                            ),
                        )
                        .child(SharedString::from(t!("sheet-branch-refused"))),
                )
            })
            .child(
                row().child(label(t!("sheet-location"))).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_family(MONOSPACED_FAMILY)
                        .text_size(px(NOTE_SIZE))
                        .text_color(color(InterfaceColorKey::TextSecondary))
                        .child(SharedString::from(folder.display().to_string())),
                ),
            )
            .child(
                row()
                    .pt(px(8.0))
                    .children(progress)
                    .child(div().flex_1())
                    .child(cancel)
                    .child(create),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_waits_for_a_name_git_would_take_and_only_a_refused_one_gets_the_note() {
        assert_eq!(
            branch_check("", "  "),
            BranchCheck {
                can_create: false,
                is_refused: false
            }
        );
        assert_eq!(
            branch_check("feat..tabs", "feat..tabs"),
            BranchCheck {
                can_create: false,
                is_refused: true
            }
        );
        assert!(branch_check("kp/feat", "feat").can_create);
    }
}
