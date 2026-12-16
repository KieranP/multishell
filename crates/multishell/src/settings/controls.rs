//! The Settings window's controls as the mockup drew them: a white face with
//! a hairline for pop-ups and buttons, a small switch, the (i) beside a label.

use gpui::{
    AnyElement, App, BoxShadow, ClickEvent, Div, ElementId, Entity, Hsla, Role, SharedString,
    Stateful, Window, black, div, point, prelude::*, px, svg,
};

use super::colors::SettingsColors;
use super::form::{CONTROL_SPACING, CONTROL_TEXT_SIZE, ROW_TEXT_SIZE, SMALL_TEXT_SIZE};
use crate::appearance::MONOSPACED_FAMILY;
use crate::components::dashed_outline::dashed_outline;
use crate::components::knob_toggle::{KnobToggleColors, SwitchFace, knob_switch};
use crate::components::popover::Popover;
use crate::components::screen_reader::{DisabledControl, read_text};
use crate::components::text_field::TextField;
use crate::components::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::HAIRLINE_THICKNESS;
use crate::words::t;

pub(crate) const CONTROL_RADIUS: f32 = 6.0;
const CONTROL_VERTICAL_INSET: f32 = 3.0;
/// AppKit's line for 12 pt text; gpui's default would make a row 3 pt taller than 36.
pub(super) const CONTROL_LINE_HEIGHT: f32 = 15.0;
pub(crate) const GLYPH_BUTTON_SIDE: f32 = 20.0;
const DISABLED_OPACITY: f32 = 0.45;
/// AppKit greys a switch's track alone and leaves its knob white.
const DISABLED_TRACK_OPACITY: f32 = 0.27;
const POP_UP_MIN_TITLE_WIDTH: f32 = 80.0;
const POP_UP_CHEVRON_SIZE: f32 = 12.0;
const GLYPH_POP_UP_CHEVRON_SIZE: f32 = 9.0;
const GLYPH_POP_UP_SIDE_INSET: f32 = 10.5;
const POP_UP_LEADING_INSET: f32 = 8.5;
const POP_UP_TRAILING_INSET: f32 = 6.0;
const BUTTON_SIDE_INSET: f32 = 9.0;
/// AppKit's push button, half a point off its pop-up at each edge.
const BUTTON_HEIGHT: f32 = 21.0;
const INFO_GLYPH_SIZE: f32 = 14.5;
const TITLE_INFO_GLYPH_SIZE: f32 = 12.7;
/// A group's title is itself in the secondary colour, which SwiftUI dims again for its (i).
const TITLE_INFO_OPACITY: f32 = 0.5;
pub(super) const SYMBOL_GLYPH_SIZE: f32 = 14.75;
/// AppKit's small switch, as macOS 26 draws it.
const SWITCH_FACE: SwitchFace = SwitchFace {
    track_width: 44.0,
    track_height: 20.0,
    knob_width: 26.0,
    knob_inset: 2.0,
    has_knob_shadow: true,
};
const FIELD_HEIGHT: f32 = 24.0;
/// AppKit's line for 13 pt text.
pub(super) const ROW_LINE_HEIGHT: f32 = 16.0;
const FIELD_SIDE_INSET: f32 = 6.0;
const FIELD_RADIUS: f32 = 5.0;
/// Drawn round the outside of the box, as AppKit's bezel is.
const FIELD_EDGE_WIDTH: f32 = 1.0;
const NUMBER_FIELD_WIDTH: f32 = 60.0;
pub(crate) const UNIT_WIDTH: f32 = 56.0;

/// Measured of AppKit's push button, tighter than any of gpui's own.
fn control_shadow() -> BoxShadow {
    BoxShadow {
        color: black().opacity(0.072),
        offset: point(px(0.0), px(1.0)),
        blur_radius: px(0.5),
        spread_radius: px(0.0),
        inset: false,
    }
}

/// The face a pop-up and a button share.
fn control_face(id: impl Into<ElementId>, colors: SettingsColors) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .py(px(CONTROL_VERTICAL_INSET))
        .line_height(px(CONTROL_LINE_HEIGHT))
        .rounded(px(CONTROL_RADIUS))
        .bg(colors.control)
        .border(px(HAIRLINE_THICKNESS))
        .border_color(colors.control_edge)
        .shadow(vec![control_shadow()])
        .text_size(px(CONTROL_TEXT_SIZE))
}

/// A row's menu, filling its control column so a card's pop-ups line up.
/// The caller opens its list on click.
pub(crate) fn pop_up_face(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    title: impl Into<SharedString>,
    is_enabled: bool,
    colors: SettingsColors,
) -> Stateful<Div> {
    let title = title.into();
    control_face(id, colors)
        .role(Role::ComboBox)
        .aria_label(label.into())
        .aria_value(title.clone())
        .when(!is_enabled, DisabledControl::reads_as_disabled)
        .relative()
        .flex_1()
        .min_w_0()
        .gap(px(4.0))
        .pl(px(POP_UP_LEADING_INSET))
        .pr(px(POP_UP_TRAILING_INSET))
        .text_size(px(ROW_TEXT_SIZE))
        .text_color(colors.text)
        .when(!is_enabled, |face| {
            face.bg(colors.disabled_control)
                .border_color(colors.control_edge.opacity(0.5))
                .text_color(colors.disabled_text)
        })
        .child(
            div()
                .flex_1()
                .min_w(px(POP_UP_MIN_TITLE_WIDTH))
                .truncate()
                .child(title),
        )
        .child(
            svg()
                .flex_none()
                .path(Icon::UpDownChevron.path())
                .size(px(POP_UP_CHEVRON_SIZE))
                .text_color(
                    colors
                        .secondary_text
                        .opacity(if is_enabled { 1.0 } else { 0.5 }),
                ),
        )
}

/// A pop-up whose choice is a glyph, only as wide as it and the chevron.
pub(crate) fn glyph_pop_up_face(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    glyph: impl IntoElement,
    colors: SettingsColors,
) -> Stateful<Div> {
    control_face(id, colors)
        .role(Role::ComboBox)
        .aria_label(label.into())
        .aria_value(value.into())
        .relative()
        .flex_none()
        .h(px(BUTTON_HEIGHT))
        .gap(px(7.5))
        .px(px(GLYPH_POP_UP_SIDE_INSET))
        .cursor_pointer()
        .child(glyph)
        .child(
            svg()
                .flex_none()
                .path(Icon::ChevronDown.path())
                .size(px(GLYPH_POP_UP_CHEVRON_SIZE))
                .text_color(colors.secondary_text),
        )
}

pub(crate) fn text_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_destructive: bool,
    is_enabled: bool,
    colors: SettingsColors,
) -> Stateful<Div> {
    let label = label.into();
    control_face(id, colors)
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .h(px(BUTTON_HEIGHT))
        .px(px(BUTTON_SIDE_INSET))
        .whitespace_nowrap()
        .text_color(if is_destructive {
            colors.destructive
        } else {
            colors.text
        })
        .when(!is_enabled, |button| {
            button.opacity(DISABLED_OPACITY).reads_as_disabled()
        })
        .child(label)
}

/// A button filled with the accent, the answer a question expects.
pub(crate) fn prominent_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    colors: SettingsColors,
) -> Stateful<Div> {
    text_button(id, label, false, true, colors)
        .bg(colors.accent)
        .border_color(colors.accent)
        .text_color(gpui::white())
}

/// The small switch alone; a row's own label names it.
pub(crate) fn switch(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_on: bool,
    is_enabled: bool,
    colors: SettingsColors,
) -> Stateful<Div> {
    let track_opacity = if is_enabled {
        1.0
    } else {
        DISABLED_TRACK_OPACITY
    };
    let track_colors = KnobToggleColors {
        label: colors.text,
        track_on: colors.accent.opacity(track_opacity),
        track_off: colors.switch_off.opacity(track_opacity),
        knob: gpui::white(),
    };
    knob_switch(id, label, is_on, SWITCH_FACE, track_colors)
        .flex_none()
        .when(!is_enabled, DisabledControl::reads_as_disabled)
}

/// The (i) beside a label: its help as a tooltip where the pointer rests, and
/// in a popover on a click, a tooltip alone being easy to miss.
pub(crate) fn info_button(
    id: impl Into<SharedString>,
    text: SharedString,
    colors: SettingsColors,
) -> AnyElement {
    info_button_drawn(id, text, INFO_GLYPH_SIZE, colors.secondary_text, colors)
}

/// The (i) beside a group's title, smaller and fainter.
pub(super) fn title_info_button(
    id: impl Into<SharedString>,
    text: SharedString,
    colors: SettingsColors,
) -> AnyElement {
    let color = colors.secondary_text.opacity(TITLE_INFO_OPACITY);
    info_button_drawn(id, text, TITLE_INFO_GLYPH_SIZE, color, colors)
}

fn info_button_drawn(
    id: impl Into<SharedString>,
    text: SharedString,
    glyph_size: f32,
    glyph_color: Hsla,
    colors: SettingsColors,
) -> AnyElement {
    let id: SharedString = id.into();
    let trigger = div()
        .id(SharedString::from(format!("{id}-info")))
        .role(Role::Button)
        .aria_label(t!("action-more-info"))
        .aria_description(text.clone())
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(GLYPH_BUTTON_SIDE))
        .cursor_pointer()
        .with_tooltip(text.clone())
        .child(
            svg()
                .path(Icon::InfoCircle.path())
                .size(px(glyph_size))
                .text_color(glyph_color),
        );
    Popover::text(
        format!("{id}-info-popover"),
        trigger,
        text,
        CONTROL_TEXT_SIZE,
        colors.popover(),
    )
    .into_any_element()
}

/// A one-glyph button: Refresh, Reveal, Use Global. `help` names it.
pub(crate) fn symbol_button(
    id: impl Into<ElementId>,
    icon: Icon,
    help: impl Into<SharedString>,
    colors: SettingsColors,
) -> Stateful<Div> {
    sized_symbol_button(id, icon, SYMBOL_GLYPH_SIZE, help, colors)
}

pub(super) fn sized_symbol_button(
    id: impl Into<ElementId>,
    icon: Icon,
    glyph_size: f32,
    help: impl Into<SharedString>,
    colors: SettingsColors,
) -> Stateful<Div> {
    let help = help.into();
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(help.clone())
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(GLYPH_BUTTON_SIDE))
        .with_tooltip(help)
        .child(
            svg()
                .path(icon.path())
                .size(px(glyph_size))
                .text_color(colors.secondary_text),
        )
}

/// A symbol button only as wide as its glyph, where a column is too tight for
/// the slot every other one holds.
pub(crate) fn tight_symbol_button(
    id: impl Into<ElementId>,
    icon: Icon,
    help: impl Into<SharedString>,
    colors: SettingsColors,
) -> Stateful<Div> {
    symbol_button(id, icon, help, colors).w(px(SYMBOL_GLYPH_SIZE))
}

/// The room a symbol button takes, held empty so rows without one line up.
pub(crate) fn glyph_slot() -> AnyElement {
    div()
        .flex_none()
        .size(px(GLYPH_BUTTON_SIDE))
        .into_any_element()
}

/// A text field in AppKit's rounded box.
pub(crate) fn field_box(
    field: &Entity<TextField>,
    is_monospaced: bool,
    colors: SettingsColors,
) -> Div {
    field_face(is_monospaced, colors).child(field.clone())
}

/// What a field shows while it takes no typing: its text, else its prompt.
/// AppKit draws it as any other.
pub(crate) fn disabled_field_box(
    id: impl Into<ElementId>,
    label: String,
    text: String,
    placeholder: String,
    is_monospaced: bool,
    colors: SettingsColors,
) -> Stateful<Div> {
    let shown = match text.is_empty() {
        true => div()
            .text_color(colors.placeholder)
            .child(placeholder.clone()),
        false => div().child(text.clone()),
    };
    field_face(is_monospaced, colors)
        .id(id)
        .role(Role::TextInput)
        .aria_label(label)
        .aria_value(text)
        .aria_placeholder(placeholder)
        .reads_as_disabled()
        .child(shown.min_w_0().truncate())
}

fn field_face(is_monospaced: bool, colors: SettingsColors) -> Div {
    let face = match is_monospaced {
        true => div()
            .font_family(MONOSPACED_FAMILY)
            .text_size(px(CONTROL_TEXT_SIZE))
            .line_height(px(CONTROL_LINE_HEIGHT)),
        false => div()
            .text_size(px(ROW_TEXT_SIZE))
            .line_height(px(ROW_LINE_HEIGHT)),
    };
    let edge = div()
        .absolute()
        .inset(px(-FIELD_EDGE_WIDTH))
        .rounded(px(FIELD_RADIUS + FIELD_EDGE_WIDTH))
        .border(px(FIELD_EDGE_WIDTH))
        .border_color(colors.field_edge);
    face.relative()
        .flex_1()
        .min_w_0()
        .h(px(FIELD_HEIGHT))
        .flex()
        .items_center()
        .px(px(FIELD_SIDE_INSET))
        .rounded(px(FIELD_RADIUS))
        .bg(colors.field)
        .text_color(colors.text)
        .child(edge)
}

/// A whole number typed in a field, its unit's slot kept so fields line up.
pub(crate) fn number_field(
    field: &Entity<TextField>,
    unit: Option<SharedString>,
    colors: SettingsColors,
) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(CONTROL_SPACING))
        .child(
            field_box(field, false, colors)
                .flex_none()
                .w(px(NUMBER_FIELD_WIDTH)),
        )
        .child(
            div()
                .w(px(UNIT_WIDTH))
                .text_size(px(ROW_TEXT_SIZE))
                .text_color(colors.text)
                .children(unit.map(|unit| read_text("unit", unit))),
        )
        .into_any_element()
}

/// A path shown in full where it fits, its start cut off where it does not.
pub(crate) fn path_text(path: SharedString, colors: SettingsColors) -> AnyElement {
    read_text("path", path)
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis_start()
        .text_right()
        .text_size(px(SMALL_TEXT_SIZE))
        .font_family(MONOSPACED_FAMILY)
        .text_color(colors.secondary_text)
        .into_any_element()
}

const OVERRIDE_START_SIDE_INSET: f32 = 8.0;
const SHORTCUT_KEYS_WIDTH: f32 = 76.0;
const SHORTCUT_KEYS_SIDE_INSET: f32 = 8.0;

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

pub(crate) fn override_start_button(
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
            .cursor_pointer()
            .with_tooltip(self.help)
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

/// Keys on the control face: a changed command's or an action's, or the
/// recorder's prompt, each at one width so they line up.
pub(crate) fn keys_face(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    is_recording: bool,
    colors: SettingsColors,
) -> Stateful<Div> {
    control_face(id, colors)
        .flex_none()
        .justify_center()
        .min_w(px(SHORTCUT_KEYS_WIDTH))
        .px(px(SHORTCUT_KEYS_SIDE_INSET))
        .whitespace_nowrap()
        .text_color(colors.text)
        .when(is_recording, |face| {
            face.border(px(2.0)).border_color(colors.accent)
        })
        .child(text.into())
}

/// Set keys, which a press records again; `help` says whose they are.
pub(crate) fn keys_button(
    id: impl Into<ElementId>,
    keys: String,
    help: String,
    colors: SettingsColors,
) -> Stateful<Div> {
    keys_face(id, keys.clone(), false, colors)
        .role(Role::Button)
        .aria_label(help.clone())
        .aria_value(keys)
        .cursor_pointer()
        .with_tooltip(help)
}
