//! A project's icon card: the field its glyph is picked from and the theme's
//! sixteen tints. Both show what is drawn; a pick writes the user's over it.

use gpui::{
    AnyElement, App, Context, Entity, Role, SharedString, Stateful, Subscription, Window, div,
    prelude::*, px,
};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::SharedProjectSettings;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::icon_glyph::{icon_glyph, picker_glyph_drawing};
use multishell_ui::components::icon_picker::{
    ICON_PICKER_WIDTH, IconPicker, IconPickerEvent, IconPickerParts, icon_picker,
};
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::popover::popover_bubble;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::glyph_pop_up_face;
use multishell_ui::components::settings_style::form::{
    FormRow, ROW_SPACING, group, label_with_info, labelled_row,
};
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::HAIRLINE_THICKNESS;
use multishell_ui::picker_glyphs::{FOLDER, PickerGlyph, PickerGroupName, picker_glyph};
use multishell_ui::theme::ANSI_SLOT_COUNT;

use super::window::SettingsView;
use crate::shared_settings::settings_in_file;
use crate::spoken;
use crate::words::t;
use crate::workspace_state::change_project_settings;

const FIELD_GLYPH_SIDE: f32 = 16.0;
const SWATCH_SPACING: f32 = 5.0;
const SWATCH_SLOT_SIDE: f32 = 19.0;
const SWATCH_DISC_SIDE: f32 = 15.0;
const SELECTED_RING: f32 = 1.5;
/// The ring stands clear of the disc, past the swatch's own slot.
const SELECTED_RING_INSET: f32 = -1.5;

/// The picker while it is up.
pub(super) struct OpenIconPicker {
    picker: Entity<IconPicker>,
    _events: Subscription,
}

impl SettingsView {
    /// Opened on the glyph drawn now, with the keyboard.
    fn toggle_icon_picker(
        &mut self,
        project: &ProjectId,
        drawn: PickerGlyph,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) {
        // The press goes on to the window's root, which would take the keyboard.
        window.prevent_default();
        if self.icon_picker.is_some() {
            self.close_icon_picker(window, cx);
            return;
        }
        let picker = cx.new(|cx| IconPicker::new(drawn, window, cx));
        let project = project.clone();
        let events = cx.subscribe_in(&picker, window, move |view, _, event, window, cx| {
            if let IconPickerEvent::Picked(glyph) = event {
                pick_glyph(&project, *glyph, cx);
            }
            view.close_icon_picker(window, cx);
        });
        self.icon_picker = Some(OpenIconPicker {
            picker,
            _events: events,
        });
        cx.notify();
    }

    fn close_icon_picker(&mut self, window: &mut Window, cx: &mut Context<SettingsView>) {
        if let Some(open) = self.icon_picker.take() {
            open.picker
                .update(cx, |picker, cx| picker.give_keyboard_back(window, cx));
            cx.notify();
        }
    }
}

fn pick_glyph(project: &ProjectId, glyph: PickerGlyph, cx: &mut App) {
    let file = settings_in_file(project, cx).cloned();
    change_project_settings(
        project,
        |settings| settings.pick_icon_glyph(Some(glyph.name), file.as_ref()),
        cx,
    );
}

fn group_title(group: PickerGroupName) -> String {
    match group {
        PickerGroupName::Files => t!("icon-group-files"),
        PickerGroupName::Code => t!("icon-group-code"),
        PickerGroupName::Network => t!("icon-group-network"),
        PickerGroupName::Infra => t!("icon-group-infra"),
        PickerGroupName::Data => t!("icon-group-data"),
        PickerGroupName::Tools => t!("icon-group-tools"),
        PickerGroupName::Devices => t!("icon-group-devices"),
        PickerGroupName::Work => t!("icon-group-work"),
        PickerGroupName::Nature => t!("icon-group-nature"),
        PickerGroupName::Animals => t!("icon-group-animals"),
        PickerGroupName::Media => t!("icon-group-media"),
        PickerGroupName::Travel => t!("icon-group-travel"),
        PickerGroupName::Time => t!("icon-group-time"),
        PickerGroupName::Symbols => t!("icon-group-symbols"),
    }
}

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
        labelled_row(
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
    let tint = in_force
        .settings
        .icon_tint()
        .map_or(colors.secondary_text, |slot| {
            theme.project_icon_rgb(slot).into()
        });
    let drawn = picker_glyph(in_force.settings.icon_glyph.as_deref());
    let name = if drawn == FOLDER {
        t!("icon-picker-folder")
    } else {
        drawn.name.to_owned()
    };
    let bubble = view.icon_picker.as_ref().map(|open| {
        let parts = IconPickerParts {
            drawn,
            label: t!("project-icon-label"),
            spoken_drawn: spoken::selectable(drawn.name, true),
            group_title,
            colors: colors.icon_picker(),
        };
        let content = icon_picker(&open.picker, parts, window, cx);
        let dismiss = cx.listener(|view, _: &(), window, cx| view.close_icon_picker(window, cx));
        popover_bubble(
            content,
            ICON_PICKER_WIDTH,
            0.0,
            colors.popover(),
            move |window, cx| dismiss(&(), window, cx),
        )
    });
    let project = in_force.id().clone();
    let glyph = picker_glyph_drawing(drawn, FIELD_GLYPH_SIDE, tint);
    let face = glyph_pop_up_face(
        "project-icon-field",
        t!("project-icon-label"),
        name,
        glyph,
        colors,
    )
    .debug_selector(|| "project-icon-field".to_owned())
    .on_menu_press_or_key(cx.listener(move |view, _, window, cx| {
        view.toggle_icon_picker(&project, drawn, window, cx);
    }));
    // Beside the face, not in it: a key pressed in the picker is not its own.
    div()
        .flex_none()
        .flex()
        .relative()
        .child(face)
        .children(bubble)
        .into_any_element()
}

fn pick_tint(project: &ProjectId, slot: Option<usize>, cx: &mut App) {
    let file = settings_in_file(project, cx).cloned();
    change_project_settings(
        project,
        |settings| settings.pick_icon_tint(slot, file.as_ref()),
        cx,
    );
}

fn tints(in_force: &Project, colors: SettingsColors, cx: &Context<SettingsView>) -> AnyElement {
    let theme = cx.global::<Appearance>().theme;
    let chosen = in_force.settings.icon_tint();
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
    let checkerboard = color
        .is_none()
        .then(|| icon_glyph(Icon::Checkerboard, SWATCH_DISC_SIDE, colors.faint_text));
    let outline = div()
        .absolute()
        .inset_0()
        .rounded_full()
        .border(px(HAIRLINE_THICKNESS))
        .border_color(colors.swatch_outline);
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
        .reached_by_tab(SWATCH_SLOT_SIDE / 2.0)
        .flex()
        .items_center()
        .justify_center()
        .child(disc)
        .children(ring)
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use multishell_ui::picker_glyphs::PICKER_GLYPH_GROUPS;
    use tempfile::TempDir;

    use super::*;
    use crate::settings::location::{SettingsLocation, SettingsSection};
    use crate::settings::test_support::{open, project_page};
    use crate::test_support::drawn_elements::click;
    use crate::workspace_state::saved_workspace;

    #[test]
    fn the_pickers_groups_are_titled_with_files_first_and_symbols_last() {
        let titles: Vec<String> = PICKER_GLYPH_GROUPS
            .iter()
            .map(|group| group_title(group.name))
            .collect();
        assert_eq!(
            titles,
            [
                "Files", "Code", "Network", "Infra", "Data", "Tools", "Devices", "Work", "Nature",
                "Animals", "Media", "Travel", "Time", "Symbols",
            ]
        );
    }

    fn icon_page(saved: Option<&str>) -> (TempDir, TestAppContext, SettingsLocation) {
        project_page(SettingsSection::General, |store, project| {
            let mut settings = store.workspace().projects[0].settings.clone();
            settings.icon_glyph = saved.map(str::to_owned);
            store.set_project_settings(project, settings);
        })
    }

    fn open_icon_picker(
        cx: &mut TestAppContext,
        location: SettingsLocation,
    ) -> (Entity<SettingsView>, &mut VisualTestContext) {
        let (view, cx) = open(cx, location);
        cx.simulate_resize(gpui::size(px(860.0), px(900.0)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("icon-picker-grid").is_none());
        click("project-icon-field", cx);
        assert!(cx.debug_bounds("icon-picker-grid").is_some());
        (view, cx)
    }

    fn saved_glyph(cx: &mut VisualTestContext) -> Option<String> {
        cx.update(|_, cx| {
            let project = &saved_workspace(cx).unwrap().projects[0];
            project.settings.icon_glyph.clone()
        })
    }

    #[test]
    fn the_icon_picker_opens_on_the_icon_drawn_and_the_arrows_and_return_pick_from_there() {
        let (_folder, mut cx, location) = icon_page(Some("hammer"));
        let (_view, cx) = open_icon_picker(&mut cx, location);
        let grid = cx.debug_bounds("icon-picker-grid").unwrap();
        let hammer = cx.debug_bounds("icon-picker-hammer").unwrap();
        assert!((hammer.center().y - grid.center().y).abs() < px(1.0));

        cx.simulate_keystrokes("right down");
        assert_eq!(saved_glyph(cx).as_deref(), Some("hammer"));
        cx.simulate_keystrokes("enter");

        assert_eq!(saved_glyph(cx).as_deref(), Some("paintbrush.pointed"));
        assert!(cx.debug_bounds("icon-picker-grid").is_none());
    }

    #[test]
    fn escape_a_press_outside_and_one_on_the_field_close_the_icon_picker_with_nothing_picked() {
        let closings: [fn(&mut VisualTestContext); 3] = [
            |cx| cx.simulate_keystrokes("escape"),
            |cx| cx.simulate_click(gpui::point(px(400.0), px(890.0)), Modifiers::none()),
            |cx| {
                let field = cx.debug_bounds("project-icon-field").unwrap();
                cx.simulate_click(field.center(), Modifiers::none());
            },
        ];
        for (index, close) in closings.into_iter().enumerate() {
            let (_folder, mut cx, location) = icon_page(Some("hammer"));
            let (_view, cx) = open_icon_picker(&mut cx, location);
            cx.simulate_keystrokes("right");

            close(cx);
            cx.run_until_parked();

            assert!(cx.debug_bounds("icon-picker-grid").is_none(), "{index}");
            assert_eq!(saved_glyph(cx).as_deref(), Some("hammer"), "{index}");
        }
    }

    #[test]
    fn the_keyboard_goes_back_to_the_settings_sidebar_once_the_icon_picker_closes() {
        let (_folder, mut cx, location) = icon_page(None);
        let (view, cx) = open_icon_picker(&mut cx, location);
        let has_sidebar_keyboard = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| view.read(cx).sidebar_focus().is_focused(window))
        };
        assert!(!has_sidebar_keyboard(cx));

        cx.simulate_keystrokes("escape");

        assert!(has_sidebar_keyboard(cx));
    }

    #[test]
    fn a_group_button_brings_its_header_to_the_top_and_a_click_picks_from_it() {
        let (_folder, mut cx, location) = icon_page(None);
        let (_view, cx) = open_icon_picker(&mut cx, location);
        assert!(cx.debug_bounds("icon-picker-hammer").is_none());

        click("icon-picker-group-5", cx);

        let grid = cx.debug_bounds("icon-picker-grid").unwrap();
        let header = cx.debug_bounds("icon-picker-header-5").unwrap();
        assert_eq!(header.top(), grid.top());
        click("icon-picker-hammer", cx);
        assert_eq!(saved_glyph(cx).as_deref(), Some("hammer"));
    }

    #[test]
    fn the_folder_picked_for_a_project_saves_no_glyph() {
        let (_folder, mut cx, location) = icon_page(Some("folder.fill"));
        let (_view, cx) = open_icon_picker(&mut cx, location);

        click("icon-picker-folder", cx);

        assert_eq!(saved_glyph(cx), None);
    }

    #[test]
    fn a_saved_name_no_build_offers_is_kept_until_another_is_picked() {
        let (_folder, mut cx, location) = icon_page(Some("sparkle.magnifyingglass"));
        let (_view, cx) = open_icon_picker(&mut cx, location);
        cx.simulate_keystrokes("escape");
        assert_eq!(saved_glyph(cx).as_deref(), Some("sparkle.magnifyingglass"));
    }
}
