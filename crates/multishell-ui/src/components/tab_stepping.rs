//! Where Tab goes. While the Mac's keyboard navigation is on it goes round the
//! sheet that is up, and on from the place of a control that has gone.

use gpui::{App, FocusHandle, Global, InteractiveElement, KeyContext, WeakFocusHandle, Window};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_platform::is_keyboard_navigation_on;

use super::text_field::{
    FocusNextField, FocusPreviousField, focus_next_field, focus_previous_field,
};
use crate::key_binding::Shortcut;

/// Tab moves on from what has it, as from a text field.
pub const KEY_CONTEXT: &str = "TabGoesOn";
/// Round a sheet over its window, whose controls Tab stays among.
pub const SHEET_KEY_CONTEXT: &str = "SheetOverWindow";
/// Round what takes no input for now.
pub const PASSED_BY_KEY_CONTEXT: &str = "PassedByTab";
/// The window's own holder of a keyboard that nothing in it has.
pub const REST_KEY_CONTEXT: &str = "KeyboardRest";

pub fn shortcuts() -> Vec<Shortcut> {
    vec![
        ("tab", Box::new(FocusNextField)),
        ("shift-tab", Box::new(FocusPreviousField)),
    ]
}

/// `element`, with Tab and Shift+Tab stepping on from what has the keyboard in it.
pub fn stepping_on_tab<E: InteractiveElement>(element: E) -> E {
    element
        .on_action(|_: &FocusNextField, window, cx| focus_next_field(window, cx))
        .on_action(|_: &FocusPreviousField, window, cx| focus_previous_field(window, cx))
}

/// `base`, from which Tab moves on too while keyboard navigation is on.
pub fn moving_on_from(base: &'static str) -> KeyContext {
    let mut context = KeyContext::default();
    context.add(base);
    if is_keyboard_navigation_on() {
        context.add(KEY_CONTEXT);
    }
    context
}

/// The last step Tab took, for the next to go on from should `reached` go.
struct LastStep {
    left: Option<WeakFocusHandle>,
    reached: WeakFocusHandle,
    direction: CycleDirection,
    /// What has the keyboard since `reached` went.
    rest: Option<WeakFocusHandle>,
}

impl Global for LastStep {}

/// Tab's way on, or Shift+Tab's back.
pub(super) fn step(direction: CycleDirection, window: &mut Window, cx: &mut App) {
    if !is_keyboard_navigation_on() {
        return focus_neighbour(direction, window, cx);
    }
    let is_in_sheet = is_focus_within(SHEET_KEY_CONTEXT, window);
    let came_back = resume(direction, is_in_sheet, window, cx);
    let left = window.focused(cx).map(|it| it.downgrade());
    if !came_back {
        focus_next_allowed(direction, is_in_sheet, window, cx);
    }
    if let Some(reached) = window.focused(cx) {
        cx.set_global(LastStep {
            left,
            reached: reached.downgrade(),
            direction,
            rest: None,
        });
    }
}

/// Hands `rest` the keyboard that what had it took along.
pub fn rest_keyboard_on(rest: &FocusHandle, window: &mut Window, cx: &mut App) {
    window.focus(rest, cx);
    let has_gone = |last: &LastStep| {
        let reached = last.reached.upgrade();
        reached.is_none_or(|it| !it.is_rendered(window))
    };
    if cx.try_global::<LastStep>().is_some_and(has_gone) {
        cx.global_mut::<LastStep>().rest = Some(rest.downgrade());
    }
}

/// Nothing in the window is being typed in or pressed.
pub fn is_keyboard_free(window: &Window, cx: &App) -> bool {
    window.focused(cx).is_none() || is_focus_within(REST_KEY_CONTEXT, window)
}

pub fn is_focus_within(key_context: &str, window: &Window) -> bool {
    let contexts = window.context_stack();
    contexts.iter().any(|it| it.contains(key_context))
}

/// Goes back to where Tab came to a control from that has gone since, and says
/// whether that is where `direction` leads, being back the way it came.
fn resume(direction: CycleDirection, is_in_sheet: bool, window: &mut Window, cx: &mut App) -> bool {
    let Some(last) = cx.try_global::<LastStep>() else {
        return false;
    };
    let is_at_rest =
        last.rest.is_some() && last.rest == window.focused(cx).map(|it| it.downgrade());
    let left = last.left.as_ref().and_then(WeakFocusHandle::upgrade);
    let Some(left) = left.filter(|it| is_at_rest && it.is_rendered(window)) else {
        return false;
    };
    let goes_back = last.direction != direction;
    window.focus(&left, cx);
    goes_back && left.tab_stop && is_stop_allowed(is_in_sheet, window)
}

fn focus_next_allowed(
    direction: CycleDirection,
    is_in_sheet: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let start = window.focused(cx);
    let mut first = None;
    loop {
        focus_neighbour(direction, window, cx);
        let reached = window.focused(cx);
        if is_stop_allowed(is_in_sheet, window) {
            return;
        }
        if reached.is_none() || reached == first {
            break;
        }
        first = first.or(reached);
    }
    match start {
        Some(start) => window.focus(&start, cx),
        None => window.blur(cx),
    }
}

/// The window behind a sheet is out of reach while the keyboard is in the sheet.
fn is_stop_allowed(is_in_sheet: bool, window: &Window) -> bool {
    !is_focus_within(PASSED_BY_KEY_CONTEXT, window)
        && (!is_in_sheet || is_focus_within(SHEET_KEY_CONTEXT, window))
}

fn focus_neighbour(direction: CycleDirection, window: &mut Window, cx: &mut App) {
    match direction {
        CycleDirection::Next => window.focus_next(cx),
        CycleDirection::Previous => window.focus_prev(cx),
    }
}
