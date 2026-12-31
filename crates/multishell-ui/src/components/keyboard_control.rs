//! Controls Tab reaches while the Mac's keyboard navigation is on, ringed where
//! the keyboard is.

use std::rc::Rc;

use gpui::{
    App, Div, Entity, FocusHandle, Focusable, Global, KeyDownEvent, Pixels, Point, Stateful,
    Window, canvas, div, prelude::*, px,
};
use multishell_platform::is_keyboard_navigation_on;

use crate::appearance::is_window_dark;
use crate::components::context_menu::MenuButton;
use crate::components::system_colors::focus_ring;
use crate::components::tab_stepping;
use crate::components::text_field::TextField;

#[cfg(any(test, feature = "test-support"))]
pub mod keys_for_test;

pub(super) const RING_WIDTH: f32 = 3.0;
pub(super) const FIELD_FOCUS_RING_SELECTOR: &str = "field-focus-ring";
const FOCUS_RING_SELECTOR: &str = "focus-ring";

/// Where a control was last pressed, for the view around it to hear of.
struct PressedControl(Point<Pixels>);

impl Global for PressedControl {}

pub trait KeyboardControl: Sized {
    /// Only for a control that is enabled. GPUI clicks it on Space, and on Return
    /// outside a sheet, whose default button has that. A menu's acts on key down.
    fn reached_by_tab(self, corner_radius: f32) -> Self;

    /// `reached_by_tab`, but a press on the control leaves the keyboard be, as
    /// AppKit has it.
    fn reached_by_tab_alone(self, corner_radius: f32) -> Self;

    /// `on_menu_press`, and Space or Return while the control has the keyboard.
    fn on_menu_press_or_key(self, toggle: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self;
}

impl KeyboardControl for Stateful<Div> {
    fn reached_by_tab(self, corner_radius: f32) -> Self {
        if !is_keyboard_navigation_on() {
            return self;
        }
        self.key_context(tab_stepping::KEY_CONTEXT)
            .tab_index(0)
            .child(FocusRing { corner_radius })
    }

    fn reached_by_tab_alone(self, corner_radius: f32) -> Self {
        if !is_keyboard_navigation_on() {
            return self;
        }
        self.reached_by_tab(corner_radius)
            .on_any_mouse_down(|event, window, cx| {
                window.prevent_default();
                cx.set_global(PressedControl(event.position));
            })
    }

    fn on_menu_press_or_key(self, toggle: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        let toggle = Rc::new(toggle);
        let toggle_by_key = toggle.clone();
        self.on_menu_press(move |_, window, cx| toggle(&(), window, cx))
            .on_key_down(move |event, window, cx| {
                if presses_a_control(event) {
                    cx.stop_propagation();
                    toggle_by_key(&(), window, cx);
                }
            })
    }
}

pub trait KeyboardView: InteractiveElement {
    /// For a view that has the keyboard itself, with no use for Tab.
    fn moves_tab_on(self) -> Self {
        match is_keyboard_navigation_on() {
            true => self.key_context(tab_stepping::KEY_CONTEXT),
            false => self,
        }
    }

    /// For a view that takes the keyboard on any press in it: a press on a
    /// control reached by Tab alone would otherwise be the only one it misses.
    fn takes_keyboard_as_controls_are_pressed(self, focus_handle: &FocusHandle) -> Self {
        if !is_keyboard_navigation_on() {
            return self;
        }
        let focus_handle = focus_handle.clone();
        self.on_any_mouse_down(move |event, window, cx| {
            let pressed = cx.try_global::<PressedControl>();
            if pressed.is_some_and(|PressedControl(place)| *place == event.position) {
                window.focus(&focus_handle, cx);
            }
        })
    }
}

impl<E: InteractiveElement> KeyboardView for E {}

fn presses_a_control(event: &KeyDownEvent) -> bool {
    let key = &event.keystroke;
    !event.is_held && !key.modifiers.modified() && matches!(&*key.key, "space" | "enter")
}

/// Drawn in a control, around it while it has the keyboard, and asks the page
/// it scrolls in to show it as the keyboard arrives.
#[derive(IntoElement)]
struct FocusRing {
    corner_radius: f32,
}

/// `inside` is a handle of the ring's own, by which it finds that the control
/// around it has the keyboard: a builder cannot reach the control's.
struct RingState {
    inside: FocusHandle,
    was_shown: bool,
}

/// Around the box it is drawn in, whose corners are of `corner_radius`.
fn ring_around(corner_radius: f32, window: &Window, cx: &App) -> Div {
    div()
        .absolute()
        .inset(px(-RING_WIDTH))
        .rounded(px(corner_radius + RING_WIDTH))
        .border(px(RING_WIDTH))
        .border_color(focus_ring(is_window_dark(window, cx)))
}

/// Drawn in a field's box, around it while the field has the keyboard, however it came to have it.
#[derive(IntoElement)]
pub struct FieldFocusRing {
    pub field: Entity<TextField>,
    pub corner_radius: f32,
}

impl RenderOnce for FieldFocusRing {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_shown = window.is_window_active() && self.field.focus_handle(cx).is_focused(window);
        div().absolute().inset_0().children(is_shown.then(|| {
            ring_around(self.corner_radius, window, cx)
                .debug_selector(|| FIELD_FOCUS_RING_SELECTOR.to_owned())
        }))
    }
}

impl RenderOnce for FocusRing {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(FOCUS_RING_SELECTOR, cx, |_, cx| RingState {
            inside: cx.focus_handle(),
            was_shown: false,
        });
        let inside = state.read(cx).inside.clone();
        // The window's own handle holds every control too, but Tab never stops there.
        let is_in_a_control = window.focused(cx).is_some_and(|it| it.tab_stop);
        let is_shown = is_in_a_control
            && window.last_input_was_keyboard()
            && inside.within_focused(window, cx);
        let is_new = state.update(cx, |state, _| {
            let is_new = is_shown && !state.was_shown;
            state.was_shown = is_shown;
            is_new
        });
        let ring = is_shown.then(|| {
            ring_around(self.corner_radius, window, cx)
                .debug_selector(|| FOCUS_RING_SELECTOR.to_owned())
        });
        let revealer = is_new.then(|| {
            canvas(
                |bounds, window, _| window.request_autoscroll(bounds),
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        });
        // Without a size, as a press landing on it would take the control's focus.
        let finder = div().absolute().size_0().track_focus(&inside);
        div()
            .absolute()
            .inset_0()
            .child(finder)
            .children(ring)
            .children(revealer)
    }
}
