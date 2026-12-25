//! The Settings window's controls as the mockup drew them: a white face with
//! a hairline for pop-ups and buttons, a small switch, the (i) beside a label.

use gpui::{
    AnyElement, App, BoxShadow, Div, ElementId, Entity, Hsla, Role, SharedString, Stateful, Window,
    black, div, point, prelude::*, px, svg,
};

use super::colors::SettingsColors;
use super::form::{CONTROL_SPACING, CONTROL_TEXT_SIZE, ROW_TEXT_SIZE, SMALL_TEXT_SIZE};
use crate::appearance::{MONOSPACED_FAMILY, code_font};
use crate::components::keyboard_control::{FieldFocusRing, KeyboardControl};
use crate::components::knob_toggle::{KnobToggleColors, SwitchFace, knob_switch};
use crate::components::popover::Popover;
use crate::components::screen_reader::{DisabledControl, read_text};
use crate::components::text_field::TextField;
use crate::components::tooltip::WithTooltip;
use crate::control_words::ControlWords;
use crate::icons::Icon;
use crate::metrics::HAIRLINE_THICKNESS;

pub const CONTROL_RADIUS: f32 = 6.0;
pub const CONTROL_VERTICAL_INSET: f32 = 3.0;
/// AppKit's line for 12 pt text; gpui's default would make a row 3 pt taller than 36.
pub const CONTROL_LINE_HEIGHT: f32 = 15.0;
pub(crate) const GLYPH_BUTTON_SIDE: f32 = 20.0;
const DISABLED_OPACITY: f32 = 0.45;
const HELD_OPACITY: f32 = 0.7;
/// AppKit greys a switch's track alone and leaves its knob white.
const DISABLED_TRACK_OPACITY: f32 = 0.27;
const POP_UP_MIN_TITLE_WIDTH: f32 = 80.0;
const POP_UP_CHEVRON_SIZE: f32 = 12.0;
const POP_UP_CHEVRON_GAP: f32 = 4.0;
/// Of a disabled pop-up's chevron and edge.
const DISABLED_POP_UP_OPACITY: f32 = 0.5;
const GLYPH_POP_UP_CHEVRON_SIZE: f32 = 9.0;
const GLYPH_POP_UP_CHEVRON_GAP: f32 = 7.5;
const GLYPH_POP_UP_SIDE_INSET: f32 = 10.5;
const POP_UP_LEADING_INSET: f32 = 8.5;
const POP_UP_TRAILING_INSET: f32 = 6.0;
const BUTTON_SIDE_INSET: f32 = 9.0;
/// AppKit's push button, half a point off its pop-up at each edge.
const BUTTON_HEIGHT: f32 = 21.0;
const INFO_GLYPH_SIZE: f32 = 14.5;
const TITLE_INFO_GLYPH_SIZE: f32 = 12.7;
/// A group's title is itself in the secondary colour, and its (i) is half that.
const TITLE_INFO_OPACITY: f32 = 0.5;
pub const BUTTON_GLYPH_SIZE: f32 = 14.75;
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
pub(crate) const ROW_LINE_HEIGHT: f32 = 16.0;
const FIELD_SIDE_INSET: f32 = 6.0;
const FIELD_RADIUS: f32 = 5.0;
/// Drawn round the outside of the box, as AppKit's bezel is.
const FIELD_EDGE_WIDTH: f32 = 1.0;
const NUMBER_FIELD_WIDTH: f32 = 60.0;
const UNIT_WIDTH: f32 = 56.0;

/// Measured of AppKit's push button, tighter than any of gpui's own.
fn control_shadow() -> BoxShadow {
    BoxShadow {
        color: black().opacity(0.07),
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
pub fn pop_up_face(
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
        .when(is_enabled, |face| face.reached_by_tab(CONTROL_RADIUS))
        .relative()
        .flex_1()
        .min_w_0()
        .gap(px(POP_UP_CHEVRON_GAP))
        .pl(px(POP_UP_LEADING_INSET))
        .pr(px(POP_UP_TRAILING_INSET))
        .text_size(px(ROW_TEXT_SIZE))
        .text_color(colors.text)
        .when(!is_enabled, |face| {
            face.bg(colors.disabled_control)
                .shadow(Vec::new())
                .border_color(colors.control_edge.opacity(DISABLED_POP_UP_OPACITY))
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
                .text_color(colors.secondary_text.opacity(match is_enabled {
                    true => 1.0,
                    false => DISABLED_POP_UP_OPACITY,
                })),
        )
}

/// A pop-up whose choice is a glyph, only as wide as it and the chevron.
pub fn glyph_pop_up_face(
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
        .reached_by_tab(CONTROL_RADIUS)
        .relative()
        .flex_none()
        .h(px(BUTTON_HEIGHT))
        .gap(px(GLYPH_POP_UP_CHEVRON_GAP))
        .px(px(GLYPH_POP_UP_SIDE_INSET))
        .child(glyph)
        .child(
            svg()
                .flex_none()
                .path(Icon::ChevronDown.path())
                .size(px(GLYPH_POP_UP_CHEVRON_SIZE))
                .text_color(colors.secondary_text),
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsButtonStyle {
    Plain,
    /// Filled with the accent, the answer a question expects.
    Prominent,
    /// Removes something, or puts back what was set.
    Destructive,
}

pub fn text_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    style: SettingsButtonStyle,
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
        .map(|button| match style {
            SettingsButtonStyle::Plain => button.text_color(colors.text),
            SettingsButtonStyle::Prominent => button
                .bg(colors.accent)
                .border_color(colors.accent)
                .text_color(gpui::white()),
            SettingsButtonStyle::Destructive => button.text_color(colors.destructive),
        })
        .when(!is_enabled, |button| {
            button.opacity(DISABLED_OPACITY).reads_as_disabled()
        })
        .when(is_enabled, |button| {
            button
                .reached_by_tab(CONTROL_RADIUS)
                .active(|held| held.opacity(HELD_OPACITY))
        })
        .child(label)
}

/// The small switch alone; a row's own label names it.
pub fn switch(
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
        track_on: colors.accent.opacity(track_opacity),
        track_off: colors.switch_off.opacity(track_opacity),
        knob: gpui::white(),
    };
    knob_switch(id, label, is_on, SWITCH_FACE, track_colors)
        .flex_none()
        .when(!is_enabled, DisabledControl::reads_as_disabled)
        .when(is_enabled, |switch| {
            switch.reached_by_tab(SWITCH_FACE.track_height / 2.0)
        })
}

/// The (i) beside a label: its help as a tooltip where the pointer rests, and
/// in a popover on a click, a tooltip alone being easy to miss.
pub fn info_button(
    id: impl Into<SharedString>,
    text: SharedString,
    colors: SettingsColors,
) -> AnyElement {
    InfoButton {
        id: id.into(),
        text,
        glyph_size: INFO_GLYPH_SIZE,
        glyph_color: colors.secondary_text,
        colors,
    }
    .into_any_element()
}

/// The (i) beside a group's title, smaller and fainter.
pub(crate) fn title_info_button(
    id: impl Into<SharedString>,
    text: SharedString,
    colors: SettingsColors,
) -> AnyElement {
    InfoButton {
        id: id.into(),
        text,
        glyph_size: TITLE_INFO_GLYPH_SIZE,
        glyph_color: colors.secondary_text.opacity(TITLE_INFO_OPACITY),
        colors,
    }
    .into_any_element()
}

#[derive(IntoElement)]
struct InfoButton {
    id: SharedString,
    text: SharedString,
    glyph_size: f32,
    glyph_color: Hsla,
    colors: SettingsColors,
}

impl RenderOnce for InfoButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let InfoButton {
            id,
            text,
            glyph_size,
            glyph_color,
            colors,
        } = self;
        let more_info = cx.global::<ControlWords>().more_info.clone().into();
        let trigger = glyph_in_slot(
            SharedString::from(format!("{id}-info")),
            Icon::InfoCircle,
            glyph_size,
            glyph_color,
            more_info,
            text.clone(),
        )
        .aria_description(text.clone());
        Popover::text(
            format!("{id}-info-popover"),
            trigger,
            text,
            CONTROL_TEXT_SIZE,
            colors.popover(),
        )
    }
}

/// A one-glyph button, which `help` names.
pub fn glyph_button(
    id: impl Into<ElementId>,
    icon: Icon,
    help: impl Into<SharedString>,
    colors: SettingsColors,
) -> Stateful<Div> {
    sized_glyph_button(id, icon, BUTTON_GLYPH_SIZE, help, colors)
}

pub(crate) fn sized_glyph_button(
    id: impl Into<ElementId>,
    icon: Icon,
    glyph_size: f32,
    help: impl Into<SharedString>,
    colors: SettingsColors,
) -> Stateful<Div> {
    let help = help.into();
    glyph_in_slot(
        id,
        icon,
        glyph_size,
        colors.secondary_text,
        help.clone(),
        help,
    )
}

fn glyph_in_slot(
    id: impl Into<ElementId>,
    icon: Icon,
    glyph_size: f32,
    glyph_color: Hsla,
    label: SharedString,
    tooltip: SharedString,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(GLYPH_BUTTON_SIDE))
        .with_tooltip(tooltip)
        .reached_by_tab(CONTROL_RADIUS)
        .child(
            svg()
                .path(icon.path())
                .size(px(glyph_size))
                .text_color(glyph_color),
        )
}

/// A glyph button only as wide as its glyph, where a column is too tight for
/// the slot every other one holds.
pub fn tight_glyph_button(
    id: impl Into<ElementId>,
    icon: Icon,
    help: impl Into<SharedString>,
    colors: SettingsColors,
) -> Stateful<Div> {
    glyph_button(id, icon, help, colors).w(px(BUTTON_GLYPH_SIZE))
}

/// The room a glyph button takes, held empty so rows without one line up.
pub fn glyph_slot() -> AnyElement {
    div()
        .flex_none()
        .size(px(GLYPH_BUTTON_SIDE))
        .into_any_element()
}

/// A text field in AppKit's rounded box.
pub fn field_box(field: &Entity<TextField>, is_monospaced: bool, colors: SettingsColors) -> Div {
    field_face(is_monospaced, colors)
        .child(field.clone())
        .child(FieldFocusRing {
            field: field.clone(),
            corner_radius: FIELD_RADIUS,
        })
}

/// What a field shows while it takes no typing: its text, else its prompt.
/// AppKit draws it as any other.
pub fn disabled_field_box(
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
            .font(code_font())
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
pub fn number_field(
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
pub fn path_text(path: SharedString, colors: SettingsColors) -> AnyElement {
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

const SHORTCUT_KEYS_WIDTH: f32 = 76.0;
const SHORTCUT_KEYS_SIDE_INSET: f32 = 8.0;
const RECORDING_RING_WIDTH: f32 = 2.0;

/// A shortcut's keys on the control face, or a recorder's prompt, each at one
/// width so they line up.
pub fn keys_face(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    is_recording: bool,
    colors: SettingsColors,
) -> Stateful<Div> {
    // Drawn over the face, so it takes no room from the text or the row.
    let ring = div()
        .absolute()
        .inset(px(-HAIRLINE_THICKNESS))
        .rounded(px(CONTROL_RADIUS))
        .border(px(RECORDING_RING_WIDTH))
        .border_color(colors.accent);
    control_face(id, colors)
        .relative()
        .flex_none()
        .justify_center()
        .h(px(BUTTON_HEIGHT))
        .min_w(px(SHORTCUT_KEYS_WIDTH))
        .px(px(SHORTCUT_KEYS_SIDE_INSET))
        .whitespace_nowrap()
        .text_color(colors.text)
        .child(text.into())
        .when(is_recording, |face| face.child(ring))
}

/// Set keys, which a press records again; `help` says whose they are.
pub fn keys_button(
    id: impl Into<ElementId>,
    keys: String,
    help: String,
    colors: SettingsColors,
) -> Stateful<Div> {
    keys_face(id, keys.clone(), false, colors)
        .role(Role::Button)
        .aria_label(help.clone())
        .aria_value(keys)
        .with_tooltip(help)
        .reached_by_tab(CONTROL_RADIUS)
}

#[cfg(test)]
mod tests {
    use gpui::{Context, TestAppContext};

    use super::*;
    use crate::components::filled_button::fills_through_a_press_for_test;

    #[test]
    fn a_keys_field_keeps_its_size_as_it_records() {
        struct TwoFields;
        impl Render for TwoFields {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let field = |id: &'static str, is_recording| {
                    keys_face(
                        id,
                        "Type the new keys",
                        is_recording,
                        SettingsColors::of(false),
                    )
                    .debug_selector(move || id.to_owned())
                };
                div()
                    .size_full()
                    .flex()
                    .items_start()
                    .child(field("at-rest", false))
                    .child(field("recording", true))
            }
        }
        let mut cx = TestAppContext::single();
        let (_, cx) = cx.add_window_view(|_, _| TwoFields);

        let at_rest = cx.debug_bounds("at-rest").unwrap().size;
        assert_eq!(cx.debug_bounds("recording").unwrap().size, at_rest);
        assert_eq!(at_rest.height, px(BUTTON_HEIGHT));
    }

    #[test]
    fn a_settings_button_is_drawn_at_seven_tenths_while_held_and_a_disabled_one_is_not() {
        let colors = SettingsColors::of(false);
        let fills = |style, is_enabled| {
            fills_through_a_press_for_test("reset", move |_| {
                text_button("reset", "Reset", style, is_enabled, colors)
                    .debug_selector(|| "reset".to_owned())
            })
        };

        for (style, face) in [
            (SettingsButtonStyle::Plain, colors.control),
            (SettingsButtonStyle::Prominent, colors.accent),
            (SettingsButtonStyle::Destructive, colors.control),
        ] {
            assert_eq!(fills(style, true), [face, face.opacity(0.7), face]);
            let [at_rest, held, _] = fills(style, false);
            assert_eq!(held, at_rest);
        }
    }

    #[test]
    fn a_command_is_typed_with_no_signs_joined() {
        let mut field = field_face(true, SettingsColors::of(false));
        assert_eq!(field.text_style().font_features, Some(code_font().features));
    }

    #[test]
    fn a_disabled_pop_up_casts_no_shadow_through_its_faint_fill() {
        let shadows = |is_enabled| {
            let colors = SettingsColors::of(false);
            let mut face = pop_up_face("model", "Model", "Default", is_enabled, colors);
            face.style().box_shadow.clone().unwrap_or_default().len()
        };

        assert_eq!((shadows(true), shadows(false)), (1, 0));
    }
}
