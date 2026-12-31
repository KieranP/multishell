//! A test's window driven by the keyboard alone.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a panic is how a test fails"
)]

use gpui::{KeyUpEvent, Keystroke, VisualTestContext};

use super::FOCUS_RING_SELECTOR;
use crate::nodes_for_test::focused_label;

pub const MORE_TABS_THAN_STOPS: usize = 80;

pub fn press(key: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(key);
    cx.run_until_parked();
}

/// GPUI clicks what has the keyboard as the key comes up.
pub fn press_and_let_go(key: &'static str, cx: &mut VisualTestContext) {
    press(key, cx);
    let keystroke = Keystroke::parse(key).unwrap();
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
}

pub fn tab_to(label: &str, cx: &mut VisualTestContext) {
    let mut reached = Vec::new();
    for _ in 0..MORE_TABS_THAN_STOPS {
        press("tab", cx);
        let focused = focused_label(cx);
        if focused.as_deref() == Some(label) {
            return;
        }
        reached.push(focused);
    }
    panic!("Tab went past {label}, to {reached:?}");
}

/// What each of `count` presses of `key` reaches.
pub fn reached_by(key: &str, count: usize, cx: &mut VisualTestContext) -> Vec<String> {
    (0..count)
        .map(|_| {
            press(key, cx);
            focused_label(cx).unwrap_or_default()
        })
        .collect()
}

pub fn is_ringed(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(FOCUS_RING_SELECTOR).is_some()
}

pub fn is_in_a_text_field(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| {
        let context = window.context_stack();
        let field = crate::components::text_field::KEY_CONTEXT;
        context.iter().any(|it| it.contains(field))
    })
}
