//! A project's icon: the glyphs the sidebar can draw and the theme's sixteen
//! tints, picked with the pointer or, for the glyphs, the arrows and Return.

use gpui::{
    AnyElement, App, Context, FocusHandle, KeyDownEvent, Role, SharedString, Stateful, div,
    prelude::*, px, svg,
};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::SharedProjectSettings;

use super::colors::SettingsColors;
use super::form::{FormRow, group, label_with_info};
use super::project_pages::write_project;
use super::window::SettingsView;
use crate::appearance::Appearance;
use crate::components::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::shared_settings::settings_in_file;
use crate::sidebar::{DRAWN_PROJECT_GLYPHS, icon_tint_slot, project_glyph};
use crate::spoken;
use crate::theme::ANSI_SLOT_COUNT;
use crate::words::t;

const CELL_SIDE: f32 = 26.0;
const GLYPH_SIDE: f32 = 15.0;
const SPACING: f32 = 4.0;
const COLUMNS: usize = 12;
const SWATCH_SIDE: f32 = 16.0;
const SELECTED_RING: f32 = 2.0;
/// The glyph a project with none chosen has.
const FOLDER: &str = "folder";

/// Where the arrows are in the palette, which takes them while focused.
pub(super) struct IconWalk {
    focus: FocusHandle,
    pub(super) highlighted: Option<usize>,
}

impl IconWalk {
    pub(super) fn new(cx: &App) -> IconWalk {
        IconWalk {
            focus: cx.focus_handle().tab_stop(true),
            highlighted: None,
        }
    }
}

/// Each drawing once, the folder first as the way back to no glyph.
fn offered_glyphs() -> Vec<(&'static str, Icon)> {
    let mut offered: Vec<(&'static str, Icon)> = vec![(FOLDER, Icon::Folder)];
    for (name, icon) in DRAWN_PROJECT_GLYPHS {
        if offered.iter().all(|(_, it)| *it != icon) {
            offered.push((name, icon));
        }
    }
    offered
}

/// The cell an arrow leads to from `cell`; Up and Down keep the column, and
/// an arrow with nowhere to go stays. `None` for any other key.
fn step(cell: usize, key: &str, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let is_on_last_row = cell / COLUMNS == last / COLUMNS;
    Some(match key {
        "left" => cell.saturating_sub(1),
        "right" => (cell + 1).min(last),
        "up" => cell.checked_sub(COLUMNS).unwrap_or(cell),
        "down" if is_on_last_row => cell,
        "down" => (cell + COLUMNS).min(last),
        _ => return None,
    })
}

fn pick_glyph(project: &ProjectId, name: &str, cx: &mut App) {
    let file = settings_in_file(project, cx).cloned();
    let glyph = (name != FOLDER).then_some(name);
    write_project(
        project,
        |settings| settings.pick_icon_glyph(glyph, file.as_ref()),
        cx,
    );
}

fn pick_tint(project: &ProjectId, slot: Option<usize>, cx: &mut App) {
    let file = settings_in_file(project, cx).cloned();
    let stored = slot.and_then(|it| i64::try_from(it).ok());
    write_project(
        project,
        |settings| settings.pick_icon_tint(stored, file.as_ref()),
        cx,
    );
}

/// Shows the icon drawn, the file's included; a pick writes the user's over it.
pub(super) fn icon_group(
    view: &SettingsView,
    project: &Project,
    in_force: &Project,
    file: &SharedProjectSettings,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> AnyElement {
    let mut rows = vec![
        FormRow::Row(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(label_with_info(
                    "project-icon",
                    t!("project-icon-label").into(),
                    Some(t!("project-icon-info").into()),
                    colors,
                ))
                .child(palette(view, in_force, colors, cx))
                .into_any_element(),
        ),
        FormRow::Row(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(label_with_info(
                    "project-tint",
                    t!("project-tint-label").into(),
                    Some(t!("project-tint-info").into()),
                    colors,
                ))
                .child(tints(in_force, colors, cx))
                .into_any_element(),
        ),
    ];
    if project.settings.takes_icon_from(file) {
        rows.push(FormRow::Caption(
            t!(
                "project-icon-from-file",
                file = SharedProjectSettings::FILE_NAME
            )
            .into(),
        ));
    }
    group(None, rows, colors)
}

fn palette(
    view: &SettingsView,
    in_force: &Project,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> AnyElement {
    let theme = cx.global::<Appearance>().theme;
    let tint = icon_tint_slot(in_force.settings.icon_tint());
    let glyph_color = tint.map_or(colors.text, |slot| theme.project_icon_rgb(slot).into());
    let drawn = project_glyph(in_force.settings.icon_glyph.as_deref());
    let offered = offered_glyphs();
    let chosen = offered.iter().position(|(_, icon)| *icon == drawn);
    let highlighted = view.icon_walk.highlighted;
    let cells: Vec<AnyElement> = offered
        .iter()
        .enumerate()
        .map(|(index, (name, icon))| {
            let (name, project) = (*name, in_force.id().clone());
            div()
                .id(SharedString::from(format!("project-icon-{name}")))
                .debug_selector(move || format!("project-icon-{name}"))
                .role(Role::Button)
                .aria_label(spoken::selectable(name, chosen == Some(index)))
                .flex()
                .items_center()
                .justify_center()
                .size(px(CELL_SIDE))
                .rounded(px(6.0))
                .cursor_pointer()
                .with_tooltip(name)
                .when(chosen == Some(index), |cell| {
                    cell.border(px(SELECTED_RING)).border_color(colors.accent)
                })
                .when(highlighted == Some(index), |cell| cell.bg(colors.well))
                .hover(|cell| cell.bg(colors.well))
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.icon_walk.highlighted = Some(index);
                    pick_glyph(&project, name, cx);
                    cx.notify();
                }))
                .child(
                    svg()
                        .path(icon.path())
                        .size(px(GLYPH_SIDE))
                        .text_color(glyph_color),
                )
                .into_any_element()
        })
        .collect();
    let mut cells = cells.into_iter();
    let rows = offered.chunks(COLUMNS).map(|row| {
        div()
            .flex()
            .flex_row()
            .gap(px(SPACING))
            .children(cells.by_ref().take(row.len()).collect::<Vec<_>>())
    });
    let rows: Vec<_> = rows.collect();
    let project = in_force.id().clone();
    div()
        .id("project-icon-palette")
        .debug_selector(|| "project-icon-palette".to_owned())
        .role(Role::Group)
        .aria_label(t!("project-icon-label"))
        .aria_value(match in_force.settings.icon_glyph.clone() {
            Some(name) => name,
            None => t!("icon-picker-folder"),
        })
        .track_focus(&view.icon_walk.focus)
        .on_key_down(cx.listener(move |view, event: &KeyDownEvent, _, cx| {
            if event.keystroke.modifiers.modified() {
                return;
            }
            let offered = offered_glyphs();
            let from = view.icon_walk.highlighted.or(chosen).unwrap_or_default();
            let key = event.keystroke.key.as_str();
            if let Some(next) = step(from, key, offered.len()) {
                view.icon_walk.highlighted = Some(next);
            } else if let ("enter", Some((name, _))) = (
                key,
                view.icon_walk.highlighted.and_then(|it| offered.get(it)),
            ) {
                pick_glyph(&project, name, cx);
            } else {
                return;
            }
            cx.stop_propagation();
            cx.notify();
        }))
        .flex()
        .flex_col()
        .gap(px(SPACING))
        .children(rows)
        .into_any_element()
}

fn tints(in_force: &Project, colors: SettingsColors, cx: &Context<SettingsView>) -> AnyElement {
    let theme = cx.global::<Appearance>().theme;
    let chosen = icon_tint_slot(in_force.settings.icon_tint());
    let swatch = |id: String, slot: Option<usize>, help: String| -> Stateful<gpui::Div> {
        let project = in_force.id().clone();
        let selector = id.clone();
        div()
            .id(SharedString::from(id))
            .debug_selector(move || selector)
            .role(Role::Button)
            .aria_label(spoken::selectable(&help, chosen == slot))
            .size(px(SWATCH_SIDE))
            .rounded_full()
            .cursor_pointer()
            .with_tooltip(help)
            .on_click(move |_, _, cx| pick_tint(&project, slot, cx))
    };
    let ringed = |swatch: Stateful<gpui::Div>, slot| {
        swatch.when(chosen == slot, |swatch| {
            swatch.border(px(SELECTED_RING)).border_color(colors.accent)
        })
    };
    let none = swatch("project-tint-none".to_owned(), None, t!("project-no-tint"))
        .border(px(1.0))
        .border_color(colors.outline);
    let slots = (0..ANSI_SLOT_COUNT).map(|slot| {
        let color: gpui::Hsla = theme.project_icon_rgb(slot).into();
        let help = t!("project-tint-slot", slot = slot);
        let swatch = swatch(format!("project-tint-{slot}"), Some(slot), help).bg(color);
        ringed(swatch, Some(slot))
    });
    div()
        .flex()
        .flex_row()
        .gap(px(SPACING))
        .child(ringed(none, None))
        .children(slots)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_drawing_is_offered_once_from_the_folder_on() {
        let offered = offered_glyphs();
        assert_eq!(offered[0], (FOLDER, Icon::Folder));
        for (index, (_, icon)) in offered.iter().enumerate() {
            assert!(offered[index + 1..].iter().all(|(_, it)| it != icon));
        }
        assert!(
            DRAWN_PROJECT_GLYPHS
                .iter()
                .all(|(_, icon)| offered.iter().any(|(_, it)| it == icon))
        );
    }

    #[test]
    fn the_arrows_walk_the_rows_and_stay_where_there_is_nowhere_to_go() {
        let count = COLUMNS + 3;
        assert_eq!(step(0, "left", count), Some(0));
        assert_eq!(step(COLUMNS - 1, "right", count), Some(COLUMNS));
        assert_eq!(step(1, "down", count), Some(COLUMNS + 1));
        assert_eq!(step(COLUMNS + 1, "up", count), Some(1));
        assert_eq!(step(COLUMNS - 1, "down", count), Some(count - 1));
        assert_eq!(step(COLUMNS + 1, "down", count), Some(COLUMNS + 1));
        assert_eq!(step(3, "up", count), Some(3));
        assert_eq!(step(count - 1, "right", count), Some(count - 1));
        assert_eq!(step(0, "a", count), None);
    }
}
