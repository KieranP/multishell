//! A text button on a fill of its own, hugging its words, as a review card's, a
//! send foot's and an All changes notice's are.

#[cfg(test)]
use gpui::{Context, Window};
use gpui::{Div, ElementId, Hsla, Role, SharedString, Stateful, div, prelude::*, px};

use crate::components::keyboard_control::KeyboardControl;
use crate::components::screen_reader::DisabledControl;
use crate::sized_text::SizedText;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

const SIDE_PADDING: f32 = 8.0;
const VERTICAL_PADDING: f32 = 2.0;
const CORNER_RADIUS: f32 = 5.0;
const DISABLED_OPACITY: f32 = 0.4;
const HELD_FILL_OPACITY: f32 = 0.8;

#[derive(Clone, Copy, Debug)]
pub struct FilledButtonColors {
    fill: Hsla,
    text: Hsla,
}

impl FilledButtonColors {
    pub fn of(theme: &Theme, section: InterfaceSection) -> FilledButtonColors {
        FilledButtonColors {
            fill: theme.interface_color(InterfaceColorKey::Fill, section),
            text: theme.interface_color(InterfaceColorKey::Text, section),
        }
    }

    /// For what the page asks to be done, in the colour of a waiting agent.
    pub fn waiting(theme: &Theme, section: InterfaceSection) -> FilledButtonColors {
        FilledButtonColors {
            fill: theme.interface_color(InterfaceColorKey::Waiting, InterfaceSection::States),
            text: theme.interface_color(InterfaceColorKey::Background, section),
        }
    }
}

/// Its id finds it in a test too. One disabled is dimmed, and the caller gives
/// it no click.
pub fn filled_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    colors: FilledButtonColors,
    text_size: f32,
    is_enabled: bool,
) -> Stateful<Div> {
    let (id, label) = (id.into(), label.into());
    div()
        .id(ElementId::from(id.clone()))
        .debug_selector(move || id.to_string())
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .flex()
        .items_center()
        .px(px(SIDE_PADDING))
        .py(px(VERTICAL_PADDING))
        .whitespace_nowrap()
        .rounded(px(CORNER_RADIUS))
        .bg(colors.fill)
        .sized_text(text_size)
        .text_color(colors.text)
        .when(!is_enabled, |button| {
            button.opacity(DISABLED_OPACITY).reads_as_disabled()
        })
        .when(is_enabled, |button| {
            button
                .active(|held| held.bg(colors.fill.opacity(HELD_FILL_OPACITY)))
                .reached_by_tab_alone(CORNER_RADIUS)
        })
        .child(label)
}

pub fn filled_button_width(label_width: f32) -> f32 {
    label_width + SIDE_PADDING * 2.0
}

/// What the button `id` is filled with at rest, held and let go.
#[cfg(test)]
pub(super) fn fills_through_a_press_for_test(
    id: &'static str,
    button: impl Fn(&Window) -> Stateful<Div> + 'static,
) -> [Hsla; 3] {
    use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext};

    type DrawnButton = Box<dyn Fn(&Window) -> Stateful<Div>>;
    struct OneButton(DrawnButton);

    impl Render for OneButton {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let button = (self.0)(window).on_click(|_, _, _| {});
            div().size_full().flex().child(button)
        }
    }

    fn fill(id: &'static str, cx: &mut VisualTestContext) -> Hsla {
        cx.run_until_parked();
        let place = cx.debug_bounds(id).unwrap().center();
        cx.update(|window, _| {
            let place = place.scale(window.scale_factor());
            let quads = window.painted_quads();
            let under = quads.iter().filter(|quad| quad.bounds.contains(&place));
            let mut fills = under.filter_map(|quad| quad.background.as_solid());
            // A border is a quad of its own, with no fill.
            fills.rfind(|fill| fill.a > 0.0).unwrap()
        })
    }

    let mut cx = TestAppContext::single();
    let (_, cx) = cx.add_window_view(|_, _| OneButton(Box::new(button)));
    let at_rest = fill(id, cx);
    let place = cx.debug_bounds(id).unwrap().center();
    cx.simulate_mouse_down(place, MouseButton::Left, Modifiers::none());
    let held = fill(id, cx);
    cx.simulate_mouse_up(place, MouseButton::Left, Modifiers::none());
    [at_rest, held, fill(id, cx)]
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, hsla};

    use super::*;

    #[test]
    fn a_button_is_its_padding_taller_than_macos_makes_its_line() {
        struct OneButton;
        impl Render for OneButton {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let colors = FilledButtonColors {
                    fill: gpui::black(),
                    text: gpui::white(),
                };
                let button = filled_button("send", "Send", colors, 11.0, true);
                div().size_full().flex().items_start().child(button)
            }
        }
        let mut cx = TestAppContext::single();
        let (_, cx) = cx.add_window_view(|_, _| OneButton);

        let height = cx.debug_bounds("send").unwrap().size.height;
        assert_eq!(height, px(14.0 + 2.0 * VERTICAL_PADDING));
    }

    #[test]
    fn a_button_is_drawn_at_four_fifths_of_its_fill_while_held_and_a_disabled_one_is_not() {
        let fill = hsla(0.6, 1.0, 0.5, 1.0);
        let fills = |is_enabled| {
            fills_through_a_press_for_test("send", move |_| {
                let colors = FilledButtonColors {
                    fill,
                    text: gpui::white(),
                };
                filled_button("send", "Send", colors, 12.0, is_enabled)
            })
        };

        assert_eq!(fills(true), [fill, fill.opacity(0.8), fill]);
        let [at_rest, held, _] = fills(false);
        assert_eq!(held, at_rest);
    }
}
