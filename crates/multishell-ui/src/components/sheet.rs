//! A sheet's frame, title, labelled rows and fields, which every sheet over
//! the window shares.

use gpui::{
    AnyElement, App, Axis, BoxShadow, Context, Div, Entity, FontWeight, Hsla, Role, ScrollHandle,
    SharedString, Stateful, Subscription, Window, black, div, point, prelude::*, px,
};

use crate::appearance::{Appearance, is_window_dark};
use crate::components::keyboard_control::{FieldFocusRing, RING_WIDTH};
use crate::components::progress_spinner::{SMALL_SPINNER_SIDE, progress_spinner};
use crate::components::revealing_rows::revealing_the_focused;
use crate::components::screen_reader::read_text;
use crate::components::scroll_bar::{fitted_under_scroll_bar, scroll_bar};
use crate::components::system_button::{SystemButtonSize, SystemButtonStyle, system_button};
use crate::components::system_colors::{
    label, secondary_label, sheet_backdrop, system_accent, text_background, window_background,
};
use crate::components::text_field::{TextField, TextFieldColors};
use crate::components::window_cover::WindowCover;
use crate::metrics::HAIRLINE_THICKNESS;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme, base_theme};

/// Whose colours a sheet takes where AppKit has none for it.
const SECTION: InterfaceSection = InterfaceSection::QuickSwitcher;

// Fixed, whatever the UI font size.
const SHEET_WIDTH: f32 = 460.0;
const SHEET_PADDING: f32 = 20.0;
const SHEET_CORNER_RADIUS: f32 = 16.0;
const EDGE_LINE_OPACITY: f32 = 0.8;
const SHADOW_OPACITY: f32 = 0.36;
const SHADOW_DROP: f32 = 20.0;
const SHADOW_BLUR: f32 = 20.0;
/// Between a sheet and the edges of a window too small for it.
const WINDOW_MARGIN: f32 = 20.0;
const TITLE_SIZE: f32 = 15.0;
const TITLE_NOTE_GAP: f32 = 3.0;
// AppKit's lines at these sizes, where GPUI's default is taller.
const TITLE_LINE_HEIGHT: f32 = 19.0;
const NOTE_LINE_HEIGHT: f32 = 15.0;
const TEXT_SIZE: f32 = 13.0;
pub(crate) const NOTE_SIZE: f32 = 12.0;
const LABEL_WIDTH: f32 = 72.0;
const ROW_GAP: f32 = 12.0;
const FIELD_HEIGHT: f32 = 24.0;
const FIELD_SIDE_PADDING: f32 = 6.0;
const FIELD_CORNER_RADIUS: f32 = 5.0;
const BUTTON_ROW_GAP: f32 = 8.0;
const BUTTON_ROW_TOP_PADDING: f32 = 8.0;
const ROWS_SELECTOR: &str = "sheet-rows";

/// What a sheet draws in: the base theme of its window's light or dark, never
/// the user's own colours (docs/design/appearance/themes.md).
pub fn sheet_theme(window: &Window, cx: &App) -> &'static Theme {
    base_theme(is_window_dark(window, cx))
}

/// A sheet's fields, in `theme`'s field colours.
pub fn sheet_field_colors(theme: &Theme) -> TextFieldColors {
    TextFieldColors {
        text: sheet_color(theme, InterfaceColorKey::FieldText),
        caret: system_accent(theme.is_dark()),
        ..TextFieldColors::in_well(theme, SECTION)
    }
}

/// Recolours a sheet's fields when its window turns light or dark, by the system or the theme.
pub fn recolor_fields_with_window<V: 'static>(
    fields: Vec<Entity<TextField>>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    let recolor = move |_: &mut V, window: &mut Window, cx: &mut Context<V>| {
        let colors = sheet_field_colors(sheet_theme(window, cx));
        for field in &fields {
            field.update(cx, |field, cx| field.set_colors(colors, cx));
        }
        cx.notify();
    };
    Subscription::join(
        cx.observe_window_appearance(window, recolor.clone()),
        cx.observe_global_in::<Appearance>(window, recolor),
    )
}

/// AppKit's colour for what `key` names, or the base theme's where AppKit has none.
pub fn sheet_color(theme: &Theme, key: InterfaceColorKey) -> Hsla {
    let is_dark = theme.is_dark();
    match key {
        InterfaceColorKey::Background => window_background(is_dark),
        InterfaceColorKey::Text | InterfaceColorKey::FieldText => label(is_dark),
        InterfaceColorKey::TextSecondary => secondary_label(is_dark),
        InterfaceColorKey::FieldBackground => text_background(is_dark),
        _ => theme.interface_color(key, SECTION),
    }
}

/// As AppKit's looks in shots of one: a dark line around it, and a soft shadow lower than it.
fn sheet_shadows() -> Vec<BoxShadow> {
    let around = BoxShadow {
        color: black().opacity(EDGE_LINE_OPACITY),
        offset: point(px(0.0), px(0.0)),
        blur_radius: px(0.0),
        spread_radius: px(HAIRLINE_THICKNESS),
        inset: false,
    };
    let below = BoxShadow {
        color: black().opacity(SHADOW_OPACITY),
        offset: point(px(0.0), px(SHADOW_DROP)),
        blur_radius: px(SHADOW_BLUR),
        spread_radius: px(0.0),
        inset: false,
    };
    vec![below, around]
}

/// Dims a window and takes its clicks, with `sheet` in its middle.
pub fn sheet_layer(id: &'static str, sheet: impl IntoElement, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .size_full()
        .p(px(WINDOW_MARGIN))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .bg(sheet_backdrop(theme.is_dark()))
        .occlude()
        .child(WindowCover)
        .child(sheet)
}

/// The sheet's box: its title and the note under it, its body, then the
/// buttons. In a window too short for it `body` alone gives way.
pub fn sheet_frame(
    title: String,
    note: String,
    body: Stateful<Div>,
    buttons: Div,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id("sheet")
        .debug_selector(|| "sheet".to_owned())
        .role(Role::Dialog)
        .aria_label(title.clone())
        .w(px(SHEET_WIDTH))
        .min_h_0()
        .p(px(SHEET_PADDING))
        .flex()
        .flex_col()
        .gap(px(ROW_GAP))
        .rounded(px(SHEET_CORNER_RADIUS))
        .shadow(sheet_shadows())
        .bg(sheet_color(theme, InterfaceColorKey::Background))
        .border(px(HAIRLINE_THICKNESS))
        .border_color(sheet_color(theme, InterfaceColorKey::Border))
        .text_size(px(TEXT_SIZE))
        .text_color(sheet_color(theme, InterfaceColorKey::Text))
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(TITLE_NOTE_GAP))
                .child(
                    read_text("sheet-title", title)
                        .text_size(px(TITLE_SIZE))
                        .line_height(px(TITLE_LINE_HEIGHT))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .children((!note.is_empty()).then(|| {
                    read_text("sheet-note", note)
                        .text_size(px(NOTE_SIZE))
                        .line_height(px(NOTE_LINE_HEIGHT))
                        .text_color(sheet_color(theme, InterfaceColorKey::TextSecondary))
                })),
        )
        .child(body)
        .child(buttons.flex_none())
}

/// A sheet's body of rows, which scroll where they do not fit, following the field
/// with the keyboard; `on_rows_scrolled` hears the wheel.
pub fn sheet_rows(
    rows: Vec<AnyElement>,
    scroll: &ScrollHandle,
    on_rows_scrolled: impl Fn(&mut Window, &mut App) + 'static,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let wheeled = scroll.clone();
    let bar = scroll_bar(
        "sheet-rows-scroll-bar",
        Axis::Vertical,
        scroll.clone(),
        sheet_color(theme, InterfaceColorKey::TextSecondary),
        window,
        cx,
    );
    let rows = div()
        .id(ROWS_SELECTOR)
        .debug_selector(|| ROWS_SELECTOR.to_owned())
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .on_scroll(move |_, window, cx| {
            if wheeled.max_offset().y > px(0.0) {
                on_rows_scrolled(window, cx);
            }
        })
        .child(revealing_the_focused(
            div()
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .p(px(RING_WIDTH))
                .children(rows),
            scroll,
        ));
    // A view that scrolls cuts off what leaves it, and a field's ring is drawn around it.
    fitted_under_scroll_bar(rows, Some(bar))
        .m(px(-RING_WIDTH))
        .id("sheet-rows-and-bar")
}

/// A label and what follows it on one line.
pub fn labelled_row(label: String, content: impl IntoElement, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ROW_GAP))
        .child(row_label(label, theme))
        .child(content)
}

fn row_label(label: String, theme: &Theme) -> Stateful<Div> {
    let label = SharedString::from(label);
    read_text(label.clone(), label)
        .flex_none()
        .w(px(LABEL_WIDTH))
        .text_color(sheet_color(theme, InterfaceColorKey::TextSecondary))
}

/// A text field's box, in the face it is set in, ringed while it has the keyboard.
pub fn field_box(field: &Entity<TextField>, theme: &Theme) -> Div {
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .h(px(FIELD_HEIGHT))
        .px(px(FIELD_SIDE_PADDING))
        .flex()
        .items_center()
        .rounded(px(FIELD_CORNER_RADIUS))
        .bg(sheet_color(theme, InterfaceColorKey::FieldBackground))
        .border(px(HAIRLINE_THICKNESS))
        .border_color(sheet_color(theme, InterfaceColorKey::FieldBorder))
        .child(field.clone())
        .child(FieldFocusRing {
            field: field.clone(),
            corner_radius: FIELD_CORNER_RADIUS,
        })
}

/// The step under way, by a spinner, at the start of the button row.
pub fn progress_note(step: String, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(BUTTON_ROW_GAP))
        .min_w_0()
        .text_size(px(NOTE_SIZE))
        .text_color(sheet_color(theme, InterfaceColorKey::TextSecondary))
        .child(progress_spinner(theme, SMALL_SPINNER_SIDE))
        .child(read_text("sheet-progress", step).truncate())
}

pub fn sheet_button(
    id: impl Into<SharedString>,
    label: String,
    style: SystemButtonStyle,
    theme: &Theme,
    window: &Window,
) -> Stateful<Div> {
    let size = SystemButtonSize::Regular;
    system_button(id, label, None, size, style, theme, window)
}

/// The buttons at the sheet's foot, after any progress, pushed to its end.
pub fn button_row(progress: Option<Div>) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(BUTTON_ROW_GAP))
        .pt(px(BUTTON_ROW_TOP_PADDING))
        .children(progress)
        .child(div().flex_1())
}

#[cfg(test)]
mod tests {
    use gpui::{Focusable, TestAppContext};

    use super::*;
    use crate::appearance::{draw_window_in_theme, platform_ui_font_family};
    use crate::components::keyboard_control::FIELD_FOCUS_RING_SELECTOR;
    use crate::metrics::{DEFAULT_UI_FONT_SIZE, Metrics};
    use crate::theme::builtin_theme;

    struct Blank;

    impl Render for Blank {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn drawn_with(theme: &str) -> TestAppContext {
        let cx = TestAppContext::single();
        cx.update(|cx| {
            cx.set_global(Appearance {
                theme: builtin_theme(theme).unwrap(),
                metrics: Metrics::new(DEFAULT_UI_FONT_SIZE),
                ui_font_family: platform_ui_font_family(cx),
            })
        });
        cx
    }

    #[test]
    fn a_sheet_over_a_window_the_theme_draws_takes_the_themes_light_or_dark_but_not_its_colours() {
        for (theme, base) in [
            ("dracula", "multishell.dark"),
            ("solarized-light", "multishell.light"),
        ] {
            let mut cx = drawn_with(theme);
            let (_, cx) = cx.add_window_view(|window, cx| {
                draw_window_in_theme(window, cx);
                Blank
            });

            let drawn_in = cx.update(|window, cx| sheet_theme(window, cx));

            assert_eq!(drawn_in.id(), base, "{theme}");
        }
    }

    #[test]
    fn a_sheet_is_drawn_on_appkits_window_background_and_not_a_panels() {
        for (theme, background) in [
            ("multishell.light", 0xFFFFFF),
            ("multishell.dark", 0x1E1E1E),
        ] {
            let theme = builtin_theme(theme).unwrap();
            let drawn_on = sheet_color(theme, InterfaceColorKey::Background);
            assert_eq!(
                drawn_on,
                Hsla::from(gpui::rgb(background)),
                "{}",
                theme.id()
            );
        }
    }

    #[test]
    fn a_sheet_over_any_other_window_follows_the_systems_light_or_dark() {
        let mut cx = drawn_with("dracula");
        let (_, cx) = cx.add_window_view(|_, _| Blank);

        let drawn_in = cx.update(|window, cx| sheet_theme(window, cx));

        assert_eq!(drawn_in.id(), "multishell.light");
    }

    #[test]
    fn a_sheets_fields_are_recoloured_as_the_theme_turns_dark() {
        let mut cx = drawn_with("multishell.light");
        let (view, cx) = cx.add_window_view(|window, cx| {
            draw_window_in_theme(window, cx);
            let colors = sheet_field_colors(sheet_theme(window, cx));
            let field = cx.new(|cx| TextField::new(colors, window, cx));
            recolor_fields_with_window(vec![field.clone()], window, cx).detach();
            FieldAndButton {
                field,
                button: cx.focus_handle(),
            }
        });

        let dark = builtin_theme("multishell.dark").unwrap();
        cx.update(|_, cx| cx.global_mut::<Appearance>().theme = dark);
        cx.run_until_parked();

        let colors = view.read_with(cx, |view, cx| view.field.read(cx).colors_for_test());
        assert_eq!(colors, sheet_field_colors(dark));
    }

    struct FieldAndButton {
        field: Entity<TextField>,
        button: gpui::FocusHandle,
    }

    impl Render for FieldAndButton {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(field_box(&self.field, sheet_theme(window, cx)))
                .child(div().track_focus(&self.button))
        }
    }

    #[test]
    fn a_field_is_ringed_while_it_has_the_keyboard_and_not_after() {
        let mut cx = TestAppContext::single();
        let (view, cx) = cx.add_window_view(|window, cx| {
            let colors = sheet_field_colors(sheet_theme(window, cx));
            FieldAndButton {
                field: cx.new(|cx| TextField::new(colors, window, cx)),
                button: cx.focus_handle(),
            }
        });
        let is_ringed = |cx: &mut gpui::VisualTestContext| {
            cx.run_until_parked();
            cx.debug_bounds(FIELD_FOCUS_RING_SELECTOR).is_some()
        };
        cx.update(|window, _| window.activate_window());
        assert!(!is_ringed(cx));

        let field = view.read_with(cx, |view, cx| view.field.focus_handle(cx));
        cx.update(|window, cx| window.focus(&field, cx));
        assert!(is_ringed(cx));

        let button = view.read_with(cx, |view, _| view.button.clone());
        cx.update(|window, cx| window.focus(&button, cx));
        assert!(!is_ringed(cx));
    }

    struct FieldInRows {
        field: Entity<TextField>,
        scroll: ScrollHandle,
    }

    impl Render for FieldInRows {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = sheet_theme(window, cx);
            let row = labelled_row("Host".to_owned(), field_box(&self.field, theme), theme);
            let rows = vec![row.into_any_element()];
            let body = sheet_rows(rows, &self.scroll, |_, _| {}, theme, window, cx);
            sheet_frame(String::new(), String::new(), body, div(), theme)
        }
    }

    #[test]
    fn the_ring_of_a_field_at_the_edge_of_a_sheets_rows_is_not_cut_off() {
        let mut cx = TestAppContext::single();
        let (view, cx) = cx.add_window_view(|window, cx| {
            let colors = sheet_field_colors(sheet_theme(window, cx));
            FieldInRows {
                field: cx.new(|cx| TextField::new(colors, window, cx)),
                scroll: ScrollHandle::new(),
            }
        });
        let field = view.read_with(cx, |view, cx| view.field.focus_handle(cx));
        cx.update(|window, cx| {
            window.activate_window();
            window.focus(&field, cx);
        });
        cx.run_until_parked();

        let ring = cx.debug_bounds(FIELD_FOCUS_RING_SELECTOR).unwrap();
        let rows = cx.debug_bounds(ROWS_SELECTOR).unwrap();

        assert_eq!(ring.intersect(&rows), ring);
    }
}
