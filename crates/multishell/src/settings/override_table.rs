//! A table of settings that follow a global or a default until they are given a value of their own,
//! and the button that starts one.

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FontWeight, Role, SharedString, Stateful, Window,
    div, prelude::*, px,
};
use multishell_ui::components::dashed_outline::dashed_outline;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::{
    CONTROL_LINE_HEIGHT, CONTROL_RADIUS, CONTROL_VERTICAL_INSET, glyph_button,
};
use multishell_ui::components::settings_style::form::{
    CONTROL_TEXT_SIZE, FormRow, ROW_TEXT_SIZE, column_heading,
};
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;

use crate::words::t;

pub(super) const COLUMN_SPACING: f32 = 10.0;
pub(super) const GLOBAL_COLUMN_WIDTH: f32 = 140.0;
const OVERRIDE_COLUMN_WIDTH: f32 = 210.0;
const OVERRIDE_CELL_SPACING: f32 = 6.0;
const OVERRIDE_START_SIDE_INSET: f32 = 8.0;
/// SF Symbols' `arrow.uturn.backward` at 13 pt.
const PUT_BACK_BUTTON_WIDTH: f32 = 16.0;

/// A project's setting beside the global it overrides, or a command beside its
/// default keys, at widths every row and its card's heading share.
pub(super) fn override_columns(
    setting: AnyElement,
    global: AnyElement,
    own: Vec<AnyElement>,
) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(COLUMN_SPACING))
        .child(div().flex_1().min_w_0().child(setting))
        .child(
            div()
                .flex_none()
                .w(px(GLOBAL_COLUMN_WIDTH))
                .min_w_0()
                .overflow_hidden()
                .child(global),
        )
        .child(
            div()
                .flex_none()
                .w(px(OVERRIDE_COLUMN_WIDTH))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(OVERRIDE_CELL_SPACING))
                .children(own),
        )
        .into_any_element()
}

/// The arrow that gives a setting back what it followed, only as wide as its
/// glyph, so what the control beside it takes is the rest of the column.
pub(super) fn put_back_button(
    id: SharedString,
    help: String,
    colors: SettingsColors,
) -> Stateful<Div> {
    glyph_button(id, Icon::UseGlobal, help, colors).w(px(PUT_BACK_BUTTON_WIDTH))
}

/// The heading row naming a table's columns.
pub(super) fn column_headings(
    title: SharedString,
    global: SharedString,
    own: SharedString,
    colors: SettingsColors,
) -> FormRow {
    FormRow::Row(override_columns(
        column_heading("setting-heading", title, colors),
        column_heading("global-heading", global, colors),
        vec![column_heading("own-heading", own, colors)],
    ))
}

/// A table row's setting name, bold where the row holds a change of its own.
pub(super) fn setting_name(
    text: impl Into<SharedString>,
    is_changed: bool,
    colors: SettingsColors,
) -> AnyElement {
    read_text("setting-name", text)
        .text_size(px(ROW_TEXT_SIZE))
        .text_color(colors.text)
        .when(is_changed, |name| name.font_weight(FontWeight::SEMIBOLD))
        .into_any_element()
}

/// What a table row's global column says, in the secondary colour.
pub(super) fn global_value(text: impl Into<SharedString>, colors: SettingsColors) -> AnyElement {
    read_text("global-value", text)
        .truncate()
        .text_size(px(ROW_TEXT_SIZE))
        .text_color(colors.secondary_text)
        .into_any_element()
}

type ClickListener = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// "Same", reading "Override" under the pointer, for a row following its
/// global or default; `help` names what a click overrides.
#[derive(IntoElement)]
pub(crate) struct OverrideStartButton {
    id: SharedString,
    help: SharedString,
    colors: SettingsColors,
    on_click: Option<ClickListener>,
}

pub(super) fn override_start_button(
    id: impl Into<SharedString>,
    help: impl Into<SharedString>,
    colors: SettingsColors,
) -> OverrideStartButton {
    OverrideStartButton {
        id: id.into(),
        help: help.into(),
        colors,
        on_click: None,
    }
}

impl OverrideStartButton {
    pub(crate) fn on_click(
        mut self,
        listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(listener));
        self
    }
}

impl RenderOnce for OverrideStartButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Hover is state, not a style: a hover style that changes `display` paints
        // a child GPUI never prepainted, which panics, and none resizes the button.
        let state = SharedString::from(format!("{}-start-hover", self.id));
        let is_hovered = window.use_keyed_state(ElementId::Name(state), cx, |_, _| false);
        let (label, text_color, outline) = if *is_hovered.read(cx) {
            let accent = self.colors.accent;
            let outline = div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .rounded(px(CONTROL_RADIUS))
                .border_1()
                .border_color(accent);
            (
                t!("project-override-start"),
                accent,
                outline.into_any_element(),
            )
        } else {
            let colors = self.colors;
            (
                t!("project-override-same"),
                colors.faint_text,
                dashed_outline(colors.outline, CONTROL_RADIUS).into_any_element(),
            )
        };
        let selector = self.id.to_string();
        div()
            .id(ElementId::Name(self.id))
            .debug_selector(move || selector.clone())
            .role(Role::Button)
            .aria_label(self.help.clone())
            .flex_none()
            .px(px(OVERRIDE_START_SIDE_INSET))
            .py(px(CONTROL_VERTICAL_INSET))
            .line_height(px(CONTROL_LINE_HEIGHT))
            .relative()
            .child(outline)
            .text_size(px(CONTROL_TEXT_SIZE))
            .text_color(text_color)
            .with_tooltip(self.help)
            .reached_by_tab(CONTROL_RADIUS)
            .on_hover(move |hovered, _, cx| {
                is_hovered.update(cx, |it, cx| {
                    *it = *hovered;
                    cx.notify();
                });
            })
            .when_some(self.on_click, |button, listener| button.on_click(listener))
            .child(label)
    }
}
