//! A text field in a filled well, as a panel's filter or search sits, with a
//! button to clear it while it holds text.

use gpui::{
    AnyElement, Div, Entity, Focusable, Hsla, MouseButton, Role, SharedString, div, prelude::*, px,
    svg,
};

use super::text_field::TextField;
use super::tooltip::WithTooltip;
use crate::components::keyboard_control::KeyboardControl;
use crate::icons::Icon;
use crate::metrics::{Metrics, SIDEBAR_ROW_SIDE_INSET};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

/// The well's height against the body text, as AppKit's search field sits.
const HEIGHT_SCALE: f32 = 1.85;
const FIELD_ITEM_GAP: f32 = 6.0;
const ACCESSORY_GAP: f32 = 4.0;
const CORNER_RADIUS: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub struct FieldWellColors {
    pub fill: Hsla,
    pub glyph: Hsla,
}

impl FieldWellColors {
    pub fn of(theme: &Theme, section: InterfaceSection) -> FieldWellColors {
        FieldWellColors {
            fill: theme.interface_color(InterfaceColorKey::Fill, section),
            glyph: theme.interface_color(InterfaceColorKey::TextTertiary, section),
        }
    }
}

pub struct FieldWell {
    pub field: Entity<TextField>,
    pub leading_glyph: Option<Icon>,
    /// The clear button's name, given while the field holds text.
    pub clear_label: Option<SharedString>,
    /// Else the clear button leaves the keyboard where it was.
    pub clear_takes_keyboard: bool,
    /// Drawn after the field and its clear button, such as a search's toggles.
    pub accessories: Vec<AnyElement>,
    pub text_size: f32,
}

pub fn well_height(metrics: Metrics) -> f32 {
    (metrics.body_size() * HEIGHT_SCALE).round()
}

/// `id` names the clear button.
pub fn field_well(
    id: &'static str,
    well: FieldWell,
    colors: FieldWellColors,
    metrics: Metrics,
) -> Div {
    let glyph = |icon: Icon| {
        svg()
            .path(icon.path())
            .flex_none()
            .size(px(metrics.glyph()))
            .text_color(colors.glyph)
    };
    let field = well.field.clone();
    let takes_keyboard = well.clear_takes_keyboard;
    let clear = well.clear_label.map(|label| {
        div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .flex_none()
            .role(Role::Button)
            .aria_label(label.clone())
            .with_tooltip(label)
            .child(glyph(Icon::XCircleFill))
            .reached_by_tab_alone(CORNER_RADIUS)
            // The press goes on to the window's root, which would take the keyboard.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(move |_, window, cx| {
                field.update(cx, |field, cx| field.clear(cx));
                if takes_keyboard {
                    window.focus(&field.focus_handle(cx), cx);
                }
            })
    });
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ACCESSORY_GAP))
        .h(px(well_height(metrics)))
        .px(px(SIDEBAR_ROW_SIDE_INSET))
        .rounded(px(CORNER_RADIUS))
        .bg(colors.fill)
        .text_size(px(well.text_size))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(FIELD_ITEM_GAP))
                .children(well.leading_glyph.map(glyph))
                .child(div().flex_1().min_w_0().child(well.field))
                .children(clear),
        )
        .children(well.accessories)
}

#[cfg(test)]
mod tests {
    use gpui::{Context, FocusHandle, Modifiers, TestAppContext, Window};

    use super::super::text_field::TextFieldColors;
    use super::*;
    use crate::components::context_menu::ContextMenuColors;
    use crate::metrics::DEFAULT_UI_FONT_SIZE;

    struct TwoPlaces {
        field: Entity<TextField>,
        elsewhere: FocusHandle,
        clear_takes_keyboard: bool,
    }

    impl Render for TwoPlaces {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let well = FieldWell {
                field: self.field.clone(),
                leading_glyph: None,
                clear_label: Some("Clear".into()),
                clear_takes_keyboard: self.clear_takes_keyboard,
                accessories: Vec::new(),
                text_size: 12.0,
            };
            let colors = FieldWellColors {
                fill: Hsla::default(),
                glyph: Hsla::default(),
            };
            div()
                .track_focus(&self.elsewhere)
                .size_full()
                .child(field_well(
                    "clear",
                    well,
                    colors,
                    Metrics::new(DEFAULT_UI_FONT_SIZE),
                ))
        }
    }

    #[test]
    fn clearing_empties_the_field_and_hands_it_the_keyboard_only_where_asked() {
        for clear_takes_keyboard in [true, false] {
            let mut cx = TestAppContext::single();
            let window = cx.add_window(|window, cx| {
                let colors = TextFieldColors {
                    text: Hsla::default(),
                    caret: Hsla::default(),
                    placeholder: Hsla::default(),
                    selection: Hsla::default(),
                    menu: ContextMenuColors::of(crate::theme::default_theme()),
                };
                let field = cx.new(|cx| TextField::new(colors, window, cx).with_text("abc"));
                TwoPlaces {
                    field,
                    elsewhere: cx.focus_handle(),
                    clear_takes_keyboard,
                }
            });
            let mut visual = gpui::VisualTestContext::from_window(window.into(), &cx);
            visual.run_until_parked();

            let clear = visual.debug_bounds("clear").unwrap();
            visual.simulate_click(clear.center(), Modifiers::none());
            visual.run_until_parked();

            window
                .update(&mut cx, |view, window, cx| {
                    let field = view.field.read(cx);
                    assert_eq!(field.text(), "");
                    let has_keyboard = field.focus_handle(cx).is_focused(window);
                    assert_eq!(has_keyboard, clear_takes_keyboard);
                })
                .unwrap();
        }
    }
}
