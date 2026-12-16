//! A sheet's frame, title, labelled rows and fields, which every sheet over
//! the window shares.

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FontWeight, Hsla, Pixels, Role, ScrollHandle,
    SharedString, Stateful, Subscription, Window, WindowAppearance, div, point, prelude::*, px,
    relative,
};

use crate::components::screen_reader::read_text;
use crate::components::state_dot::{StateDotKind, state_dot};
use crate::components::text_field::{TextField, TextFieldColors};
use crate::metrics::HAIRLINE_THICKNESS;
use crate::terminal::MONOSPACED_FAMILY;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme, base_theme};

// Fixed, as Swift's sheets were.
const SHEET_WIDTH: f32 = 460.0;
const SHEET_PADDING: f32 = 20.0;
const SHEET_CORNER_RADIUS: f32 = 10.0;
const TITLE_SIZE: f32 = 15.0;
const TEXT_SIZE: f32 = 13.0;
pub(crate) const NOTE_SIZE: f32 = 12.0;
pub(crate) const LABEL_WIDTH: f32 = 72.0;
pub(crate) const ROW_GAP: f32 = 12.0;
const FIELD_HEIGHT: f32 = 24.0;
const FIELD_SIDE_PADDING: f32 = 6.0;
const MULTI_LINE_FIELD_PADDING: f32 = 4.0;
/// AppKit's line at 13 points is about 16 tall, where GPUI's default is 21.
const MULTI_LINE_FIELD_LINE_HEIGHT: f32 = 1.25;
const FIELD_CORNER_RADIUS: f32 = 5.0;
const PROGRESS_DOT_SIZE: f32 = 10.0;
const BUTTON_ROW_TOP_PADDING: f32 = 8.0;
/// Around a field scrolled into view: its box's padding and border, and a little air.
const REVEAL_MARGIN: f32 = 8.0;

/// What a sheet draws in: the base theme of the system's light or dark, never
/// the user's, as dialogs follow the system (Docs/design/appearance/themes.md).
pub(crate) fn sheet_theme(window: &Window) -> &'static Theme {
    theme_for(window.appearance())
}

/// A sheet's fields, in `theme`'s field colours.
pub(crate) fn sheet_field_colors(theme: &Theme) -> TextFieldColors {
    TextFieldColors {
        text: color(theme, InterfaceColorKey::FieldText),
        placeholder: color(theme, InterfaceColorKey::FieldTextSecondary),
        selection: color(theme, InterfaceColorKey::SelectionBackground),
    }
}

/// Recolours a sheet's fields when the system turns light or dark.
pub(crate) fn recolor_fields_with_system<V: 'static>(
    fields: Vec<Entity<TextField>>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    cx.observe_window_appearance(window, move |_, window, cx| {
        let colors = sheet_field_colors(sheet_theme(window));
        for field in &fields {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        cx.notify();
    })
}

fn theme_for(appearance: WindowAppearance) -> &'static Theme {
    let is_dark = matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    );
    base_theme(is_dark)
}

fn color(theme: &Theme, key: InterfaceColorKey) -> Hsla {
    theme.interface_color(key, InterfaceSection::QuickSwitcher)
}

/// The sheet's box: its title and the note under it, its body, then the
/// buttons. In a window too short for it `body` alone gives way.
pub(crate) fn sheet_frame(
    title: String,
    note: String,
    body: Stateful<Div>,
    buttons: Div,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id("sheet")
        .role(Role::Dialog)
        .aria_label(title.clone())
        .w(px(SHEET_WIDTH))
        .min_h_0()
        .p(px(SHEET_PADDING))
        .flex()
        .flex_col()
        .gap(px(ROW_GAP))
        .rounded(px(SHEET_CORNER_RADIUS))
        .bg(color(theme, InterfaceColorKey::Background))
        .border(px(HAIRLINE_THICKNESS))
        .border_color(color(theme, InterfaceColorKey::Border))
        .text_size(px(TEXT_SIZE))
        .text_color(color(theme, InterfaceColorKey::Text))
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    read_text("sheet-title", title)
                        .text_size(px(TITLE_SIZE))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .children((!note.is_empty()).then(|| {
                    read_text("sheet-note", note)
                        .text_size(px(NOTE_SIZE))
                        .text_color(color(theme, InterfaceColorKey::TextSecondary))
                })),
        )
        .child(body)
        .child(buttons.flex_none())
}

/// A sheet's body of rows, which scroll where they do not fit, following the field
/// with the keyboard; `on_rows_scrolled` hears the wheel.
pub(crate) fn sheet_rows(
    rows: Vec<AnyElement>,
    scroll: &ScrollHandle,
    on_rows_scrolled: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (revealed, wheeled) = (scroll.clone(), scroll.clone());
    div()
        .id("sheet-rows")
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .on_scroll(move |_, window, cx| {
            if wheeled.max_offset().y > px(0.0) {
                on_rows_scrolled(window, cx);
            }
        })
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .children(rows)
                .on_children_prepainted(move |_, window, cx| {
                    if let Some(field) = window.take_autoscroll() {
                        reveal(field, &revealed, window, cx);
                    }
                }),
        )
}

/// The rows are laid out by then, so the scroll shows in the next frame.
fn reveal(field: Bounds<Pixels>, scroll: &ScrollHandle, window: &mut Window, cx: &mut App) {
    let shown = scroll.bounds();
    let margin = px(REVEAL_MARGIN);
    let below = field.bottom() + margin - shown.bottom();
    let above = shown.top() + margin - field.top();
    let moved = if below > px(0.0) {
        -below
    } else if above > px(0.0) {
        above
    } else {
        return;
    };
    let offset = scroll.offset();
    let y = (offset.y + moved).clamp(-scroll.max_offset().y, px(0.0));
    if y != offset.y {
        scroll.set_offset(point(offset.x, y));
        window.defer(cx, |window, _| window.refresh());
    }
}

/// A label and what follows it on one line.
pub(crate) fn labelled_row(label: String, content: impl IntoElement, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ROW_GAP))
        .child(row_label(label, theme))
        .child(content)
}

/// A label level with the first line of a field several lines tall.
pub(crate) fn top_labelled_row(label: String, content: impl IntoElement, theme: &Theme) -> Div {
    let label = row_label(label, theme)
        .pt(px(MULTI_LINE_FIELD_PADDING + HAIRLINE_THICKNESS))
        .line_height(relative(MULTI_LINE_FIELD_LINE_HEIGHT));
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(ROW_GAP))
        .child(label)
        .child(content)
}

fn row_label(label: String, theme: &Theme) -> Stateful<Div> {
    let label = SharedString::from(label);
    read_text(label.clone(), label)
        .flex_none()
        .w(px(LABEL_WIDTH))
        .text_color(color(theme, InterfaceColorKey::TextSecondary))
}

/// A text field's box, in the monospaced face.
pub(crate) fn field_box(field: impl IntoElement, theme: &Theme) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .h(px(FIELD_HEIGHT))
        .px(px(FIELD_SIDE_PADDING))
        .flex()
        .items_center()
        .rounded(px(FIELD_CORNER_RADIUS))
        .bg(color(theme, InterfaceColorKey::FieldBackground))
        .border(px(HAIRLINE_THICKNESS))
        .border_color(color(theme, InterfaceColorKey::FieldBorder))
        .font_family(MONOSPACED_FAMILY)
        .child(field)
}

/// A multi-line text field's box, in the UI face, as tall as the field.
pub(crate) fn multi_line_field_box(field: impl IntoElement, theme: &Theme) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .px(px(FIELD_SIDE_PADDING))
        .py(px(MULTI_LINE_FIELD_PADDING))
        .rounded(px(FIELD_CORNER_RADIUS))
        .bg(color(theme, InterfaceColorKey::FieldBackground))
        .border(px(HAIRLINE_THICKNESS))
        .border_color(color(theme, InterfaceColorKey::FieldBorder))
        .line_height(relative(MULTI_LINE_FIELD_LINE_HEIGHT))
        .child(field)
}

/// The step under way, by a spinning dot, at the start of the button row.
pub(crate) fn progress_note(step: String, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .min_w_0()
        .text_size(px(NOTE_SIZE))
        .text_color(color(theme, InterfaceColorKey::TextSecondary))
        .child(state_dot(
            StateDotKind::OrbitingArc,
            theme.interface_color(InterfaceColorKey::Working, InterfaceSection::States),
            PROGRESS_DOT_SIZE,
        ))
        .child(read_text("sheet-progress", step).truncate())
}

/// The buttons at the sheet's foot, after any progress, pushed to its end.
pub(crate) fn button_row(progress: Option<Div>) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ROW_GAP))
        .pt(px(BUTTON_ROW_TOP_PADDING))
        .children(progress)
        .child(div().flex_1())
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::appearance::{Appearance, ui_font_family};
    use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
    use crate::theme::known_theme;

    struct Blank;

    impl Render for Blank {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div()
        }
    }

    #[test]
    fn a_sheet_follows_the_systems_light_or_dark_whatever_the_theme() {
        let mut cx = TestAppContext::single();
        cx.update(|cx| {
            cx.set_global(Appearance {
                theme: known_theme("dracula", cx).unwrap(),
                metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
                ui_font_family: ui_font_family(cx),
            })
        });
        let (_, cx) = cx.add_window_view(|_, _| Blank);

        let drawn_in = cx.update(|window, _| sheet_theme(window));

        let light = cx.read(|cx| known_theme("multishell.light", cx)).unwrap();
        assert!(std::ptr::eq(drawn_in, light));
    }

    #[test]
    fn a_dark_system_draws_a_sheet_in_the_dark_base_theme() {
        let cx = TestAppContext::single();
        let dark = cx.read(|cx| known_theme("multishell.dark", cx)).unwrap();
        for appearance in [WindowAppearance::Dark, WindowAppearance::VibrantDark] {
            assert!(std::ptr::eq(theme_for(appearance), dark), "{appearance:?}");
        }
        let light = cx.read(|cx| known_theme("multishell.light", cx)).unwrap();
        assert!(std::ptr::eq(
            theme_for(WindowAppearance::VibrantLight),
            light
        ));
    }
}
