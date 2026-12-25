//! A project's Actions page: its own commands, dragged into order, and those of
//! the repository's file.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, DragMoveEvent, SharedString, Window, div, prelude::*, px};
use multishell_core::model::settings::{ProjectAction, SharedProjectSettings};
use multishell_ui::appearance::code_font;
use multishell_ui::components::row_insertion::insertion_line;
use multishell_ui::components::screen_reader::{DisabledControl, read_text, undrawn_button};
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::{
    CONTROL_LINE_HEIGHT, SettingsButtonStyle, field_box, info_button, text_button,
    tight_glyph_button,
};
use multishell_ui::components::settings_style::form::{
    CONTROL_TEXT_SIZE, FormRow, ROW_TEXT_SIZE, caption, column_heading, group,
};
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use uuid::Uuid;

use super::{ProjectPage, project_settings};
use crate::hidden_characters::with_hidden_characters_spelled_out;
use crate::project_actions;
use crate::settings::action_drag::{self, DraggedAction};
use crate::settings::action_keys;
use crate::settings::override_table::COLUMN_SPACING;
use crate::settings::window::{FieldShape, SettingsView};
use crate::words::t;
use crate::workspace_state::change_project_settings;

const ACTION_NAME_WIDTH: f32 = 130.0;
const ACTION_KEYS_WIDTH: f32 = 120.0;
const ACTION_KEYS_SPACING: f32 = 6.0;
const ACTION_HANDLE_SPACING: f32 = 6.0;
const ACTION_NOTE_GAP: f32 = 2.0;

/// An action row's index, whether it is the row in the air, and the edge
/// its insertion line is on, `None` for no line.
#[derive(Clone, Copy)]
struct RowPlace {
    index: usize,
    is_last: bool,
    is_dragged: bool,
    line_after: Option<bool>,
    /// How far below its place it is drawn, on its way there.
    displacement: f32,
}

impl ProjectPage<'_> {
    pub(super) fn actions(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let colors = self.colors;
        let mut rows = vec![action_headings(t!("actions-added-here"), colors)];
        let actions = self.settings().actions.clone();
        if actions.is_empty() {
            rows.push(FormRow::Row(
                read_text("actions-empty", t!("actions-empty"))
                    .text_size(px(ROW_TEXT_SIZE))
                    .text_color(colors.secondary_text)
                    .into_any_element(),
            ));
        }
        let drag = view.action_drag.filter(|_| cx.has_active_drag());
        let order = action_order(&actions);
        let line = drag
            .and_then(|drag| drag.destination(&order))
            .map(|(drop, _)| drop);
        let now = cx.background_executor().now();
        if view.action_row_slides.are_moving(now) {
            window.request_animation_frame();
        }
        for (index, action) in actions.iter().enumerate() {
            let place = RowPlace {
                index,
                is_last: index + 1 == actions.len(),
                is_dragged: drag.is_some_and(|it| it.dragged == action.row),
                line_after: line.filter(|it| it.row == index).map(|it| it.is_after),
                displacement: view.action_row_slides.displacement(action.row, now),
            };
            rows.push(self.action_row(view, action, place, window, cx));
        }
        let project = self.id();
        let add = text_button(
            "actions-add",
            t!("actions-add"),
            SettingsButtonStyle::Plain,
            true,
            colors,
        )
        .debug_selector(|| "actions-add".to_owned())
        .on_click(move |_, _, cx| {
            change_project_settings(
                &project,
                |settings| settings.actions.push(ProjectAction::new("", "")),
                cx,
            );
        })
        .into_any_element();
        let info = info_button("actions-add", t!("actions-info").into(), colors);
        rows.push(FormRow::Row(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(add)
                .child(info)
                .into_any_element(),
        ));
        std::iter::once(group(None, rows, colors))
            .chain(self.file_actions_table(view, cx))
            .collect()
    }

    /// The file's actions, read only but for their keys; their names faint
    /// until a yes lets them run.
    fn file_actions_table(
        &self,
        view: &SettingsView,
        cx: &Context<SettingsView>,
    ) -> Option<AnyElement> {
        let colors = self.colors;
        let in_file = self.file.actions.as_deref()?;
        let own = &self.settings().actions;
        let name_color = match self.settings().trusts_shared_settings(&self.file) {
            true => colors.text,
            false => colors.faint_text,
        };
        let title = t!(
            "inherited-from-file",
            file = SharedProjectSettings::FILE_NAME
        );
        let rows = in_file.iter().map(|action| {
            let is_replaced = own
                .iter()
                .any(|it| it.is_filled_in() && it.name == action.name);
            let name = read_text("name", with_hidden_characters_spelled_out(&action.name))
                .text_size(px(ROW_TEXT_SIZE))
                .text_color(name_color);
            // The page's Trust button covers what two lines cut off, so the tooltip holds it.
            let whole_command = with_hidden_characters_spelled_out(&action.command);
            let command = read_text("command", whole_command.clone())
                .debug_selector(|| "file-action-command".to_owned())
                .with_tooltip(whole_command)
                .line_clamp(2)
                .text_ellipsis()
                .font(code_font())
                .text_size(px(CONTROL_TEXT_SIZE))
                .line_height(px(CONTROL_LINE_HEIGHT))
                .text_color(colors.secondary_text);
            let note = is_replaced.then(|| {
                div()
                    .debug_selector(|| "file-action-replaced".to_owned())
                    .child(caption(t!("actions-replaced-by-added-here").into(), colors))
            });
            let keys = action_keys::holds_its_own_keys(action, own).then(|| {
                let held = self.settings().action_shortcuts.keys(&action.name);
                action_keys::keys_cell(view, &self.id(), action, held, colors, cx)
            });
            FormRow::Row(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(ACTION_NOTE_GAP))
                    .child(action_columns(
                        name.into_any_element(),
                        command.into_any_element(),
                        keys.into_iter().collect(),
                    ))
                    .children(note)
                    .into_any_element(),
            )
        });
        let headings = action_headings(title, colors);
        let rows = std::iter::once(headings).chain(rows).collect();
        Some(group(None, rows, colors))
    }

    /// Fields keyed by the action's row id, so a removal above keeps each
    /// field on its own action.
    fn action_row(
        &self,
        view: &mut SettingsView,
        action: &ProjectAction,
        place: RowPlace,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> FormRow {
        let colors = self.colors;
        let row = action.row;
        let project = self.id();
        let name = view.committed_field(
            &format!("action-name-{row}"),
            t!("actions-name"),
            action.name.clone(),
            t!("actions-name"),
            FieldShape::OneLine,
            Rc::new({
                let project = project.clone();
                move |text, cx| project_actions::rename_action(&project, row, text, cx)
            }),
            window,
            cx,
        );
        let read_from = project.clone();
        let command = view.field(
            &format!("action-command-{row}"),
            t!("actions-command"),
            move |cx| {
                let settings = project_settings(&read_from, cx);
                let action = settings.actions.into_iter().find(|it| it.row == row);
                action.map(|it| it.command).unwrap_or_default()
            },
            Some(t!("actions-command")),
            FieldShape::OneLine,
            Rc::new({
                let project = project.clone();
                move |text, cx| {
                    change_project_settings(
                        &project,
                        |settings| {
                            if let Some(it) = settings.actions.iter_mut().find(|it| it.row == row) {
                                it.command = text.to_owned();
                            }
                        },
                        cx,
                    )
                }
            }),
            window,
            cx,
        );
        let mut keys: Vec<AnyElement> = Vec::new();
        if action.has_name() {
            let held = self.settings().action_shortcuts.keys(&action.name);
            keys.push(action_keys::keys_cell(
                view, &project, action, held, colors, cx,
            ));
        }
        let removed = project.clone();
        keys.push(
            tight_glyph_button(
                SharedString::from(format!("action-remove-{row}")),
                Icon::MinusCircle,
                t!("actions-remove-help", name = action.name.clone()),
                colors,
            )
            .ml_auto()
            .on_click(move |_, _, cx| project_actions::remove_action(&removed, row, cx))
            .into_any_element(),
        );
        let index = place.index;
        let name_cell = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(ACTION_HANDLE_SPACING))
            .child(
                action_drag::drag_handle(row, &action.name, colors)
                    .debug_selector(move || format!("action-drag-{index}")),
            )
            .child(field_box(&name, false, colors))
            .into_any_element();
        let columns = action_columns(
            name_cell,
            field_box(&command, true, colors).into_any_element(),
            keys,
        );
        let moved = project.clone();
        let move_to = |id, label, destination, is_at_end| {
            let project = project.clone();
            undrawn_button(id, label, move |_, _, cx| {
                change_project_settings(
                    &project,
                    |settings| settings.move_action(row, destination),
                    cx,
                );
            })
            .when(is_at_end, DisabledControl::reads_as_disabled)
        };
        let move_up = move_to(
            "move-up",
            t!("actions-move-up"),
            index.saturating_sub(1),
            index == 0,
        );
        let move_down = move_to(
            "move-down",
            t!("actions-move-down"),
            index + 1,
            place.is_last,
        );
        FormRow::Movable(
            SharedString::from(format!("action-row-{row}")),
            action_drag::drop_target(columns, place.is_dragged)
                .top(px(place.displacement))
                .child(move_up)
                .child(move_down)
                .debug_selector(move || format!("action-row-{index}"))
                .when_some(place.line_after, |target, is_after| {
                    target.child(insertion_line(is_after, colors.accent))
                })
                .on_drag_move(cx.listener(
                    move |view, event: &DragMoveEvent<DraggedAction>, _, cx| {
                        view.action_row_slides.measured(row, event);
                        let Some(next) =
                            action_drag::drag_after_move(view.action_drag, index, event)
                        else {
                            return;
                        };
                        if view.action_drag != Some(next) {
                            view.action_drag = Some(next);
                            cx.notify();
                        }
                    },
                ))
                .on_drop(cx.listener(move |view, dragged: &DraggedAction, _, cx| {
                    let drag = view.action_drag.take();
                    cx.notify();
                    let Some(drag) = drag.filter(|it| {
                        it.dragged == dragged.0 && it.drop.is_some_and(|drop| drop.row == index)
                    }) else {
                        return;
                    };
                    let order_now = |cx: &App| action_order(&project_settings(&moved, cx).actions);
                    let before = order_now(cx);
                    let Some((_, destination)) = drag.destination(&before) else {
                        return;
                    };
                    change_project_settings(
                        &moved,
                        |settings| settings.move_action(drag.dragged, destination),
                        cx,
                    );
                    if !cx.reduce_motion() {
                        let now = cx.background_executor().now();
                        let after = order_now(cx);
                        view.action_row_slides.dropped(&before, &after, now);
                    }
                }))
                .into_any_element(),
        )
    }
}

fn action_order(actions: &[ProjectAction]) -> Vec<Uuid> {
    actions.iter().map(|it| it.row).collect()
}

fn action_headings(title: String, colors: SettingsColors) -> FormRow {
    FormRow::Row(action_columns(
        column_heading("name-heading", title, colors),
        column_heading("command-heading", t!("actions-column-command"), colors),
        vec![column_heading(
            "keys-heading",
            t!("actions-column-keys"),
            colors,
        )],
    ))
}

/// The Actions page's three columns at one width for its heading and every
/// row: the name, the command taking what is left, and the keys.
fn action_columns(name: AnyElement, command: AnyElement, keys: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(COLUMN_SPACING))
        .child(div().flex_none().w(px(ACTION_NAME_WIDTH)).child(name))
        .child(div().flex_1().min_w_0().child(command))
        .child(
            div()
                .flex_none()
                .w(px(ACTION_KEYS_WIDTH))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(ACTION_KEYS_SPACING))
                .children(keys),
        )
        .into_any_element()
}
