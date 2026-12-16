//! A project's icon card: the field its glyph is picked from and the theme's
//! sixteen tints. Both show what is drawn; a pick writes the user's over it.

use gpui::{
    AnyElement, App, Context, Role, SharedString, Stateful, Window, div, prelude::*, px, svg,
};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::SharedProjectSettings;

use super::colors::SettingsColors;
use super::controls::glyph_pop_up_face;
use super::form::{FormRow, ROW_SPACING, group, label_with_info, labeled};
use super::icon_palette::{PALETTE_WIDTH, icon_palette};
use super::project_pages::write_project;
use super::window::SettingsView;
use crate::appearance::Appearance;
use crate::components::context_menu::MenuButton;
use crate::components::popover::popover_bubble;
use crate::components::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::HAIRLINE_THICKNESS;
use crate::project_glyphs::{FOLDER, project_glyph};
use crate::shared_settings::settings_in_file;
use crate::sidebar::icon_tint_slot;
use crate::spoken;
use crate::theme::ANSI_SLOT_COUNT;
use crate::words::t;

const FIELD_GLYPH_SIDE: f32 = 16.0;
const SWATCH_SPACING: f32 = 5.0;
const SWATCH_SLOT_SIDE: f32 = 19.0;
const SWATCH_DISC_SIDE: f32 = 15.0;
const SELECTED_RING: f32 = 1.5;
/// The ring stands clear of the disc, past the swatch's own slot.
const SELECTED_RING_INSET: f32 = -1.5;

pub(super) fn icon_group(
    view: &SettingsView,
    project: &Project,
    in_force: &Project,
    file: &SharedProjectSettings,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> AnyElement {
    let mut rows = vec![
        labeled(
            "project-icon",
            t!("project-icon-label"),
            Some(t!("project-icon-info").into()),
            vec![icon_field(view, in_force, colors, window, cx)],
            colors,
        ),
        FormRow::Row(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(ROW_SPACING))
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

/// Untinted, the window's grey, not the theme's, which may vanish on its page.
fn icon_field(
    view: &SettingsView,
    in_force: &Project,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> AnyElement {
    let theme = cx.global::<Appearance>().theme;
    let tint = icon_tint_slot(in_force.settings.icon_tint())
        .map_or(colors.secondary_text, |slot| {
            theme.project_icon_rgb(slot).into()
        });
    let drawn = project_glyph(in_force.settings.icon_glyph.as_deref());
    let name = if drawn == FOLDER {
        t!("icon-picker-folder")
    } else {
        drawn.name.to_owned()
    };
    let bubble = view.icon_palette.as_ref().map(|palette| {
        let content = icon_palette(palette, in_force.id(), drawn, colors, window, cx);
        let dismiss = cx.listener(|view, _: &(), window, cx| view.close_icon_palette(window, cx));
        popover_bubble(
            content,
            PALETTE_WIDTH,
            0.0,
            colors.popover(),
            move |window, cx| dismiss(&(), window, cx),
        )
    });
    let glyph = svg()
        .flex_none()
        .path(drawn.path)
        .size(px(FIELD_GLYPH_SIDE))
        .text_color(tint);
    glyph_pop_up_face(
        "project-icon-field",
        t!("project-icon-label"),
        name,
        glyph,
        colors,
    )
    .debug_selector(|| "project-icon-field".to_owned())
    .on_menu_press(cx.listener(move |view, _, window, cx| {
        view.toggle_icon_palette(drawn, window, cx);
    }))
    .children(bubble)
    .into_any_element()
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

fn tints(in_force: &Project, colors: SettingsColors, cx: &Context<SettingsView>) -> AnyElement {
    let theme = cx.global::<Appearance>().theme;
    let chosen = icon_tint_slot(in_force.settings.icon_tint());
    let swatches = std::iter::once(None)
        .chain((0..ANSI_SLOT_COUNT).map(Some))
        .map(|slot| {
            let (id, help) = match slot {
                None => ("project-tint-none".to_owned(), t!("project-no-tint")),
                Some(slot) => (
                    format!("project-tint-{slot}"),
                    t!("project-tint-slot", slot = slot),
                ),
            };
            let color = slot.map(|slot| theme.project_icon_rgb(slot).into());
            let project = in_force.id().clone();
            swatch(id, help, color, chosen == slot, colors)
                .on_click(move |_, _, cx| pick_tint(&project, slot, cx))
        });
    div()
        .flex()
        .flex_row()
        .gap(px(SWATCH_SPACING))
        .children(swatches)
        .into_any_element()
}

/// A disc in the tint, checked for none. It is outlined, as the theme's white
/// would vanish on a light page and its black on a dark one.
fn swatch(
    id: String,
    help: String,
    color: Option<gpui::Hsla>,
    is_selected: bool,
    colors: SettingsColors,
) -> Stateful<gpui::Div> {
    let selector = id.clone();
    let checkerboard = color.is_none().then(|| {
        svg()
            .path(Icon::Checkerboard.path())
            .size(px(SWATCH_DISC_SIDE))
            .text_color(colors.faint_text)
    });
    let outline = div()
        .absolute()
        .inset_0()
        .rounded_full()
        .border(px(HAIRLINE_THICKNESS))
        .border_color(colors.outline);
    let disc = div()
        .relative()
        .size(px(SWATCH_DISC_SIDE))
        .rounded_full()
        .when_some(color, |disc, color| disc.bg(color))
        .children(checkerboard)
        .child(outline);
    let ring = is_selected.then(|| {
        div()
            .absolute()
            .inset(px(SELECTED_RING_INSET))
            .rounded_full()
            .border(px(SELECTED_RING))
            .border_color(colors.accent)
    });
    div()
        .id(SharedString::from(id))
        .debug_selector(move || selector)
        .role(Role::Button)
        .aria_label(spoken::selectable(&help, is_selected))
        .with_tooltip(help)
        .relative()
        .size(px(SWATCH_SLOT_SIDE))
        .flex()
        .items_center()
        .justify_center()
        .child(disc)
        .children(ring)
}
