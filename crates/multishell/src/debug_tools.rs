//! View > Enable Debug Tools: what measures the app, on for this launch alone.
//! See Docs/design/debug-tools.md.

use gpui::{App, Global};

/// Never saved, as measuring costs something every second it is on.
#[derive(Default)]
pub(crate) struct DebugToolsSwitch {
    is_on: bool,
}

impl Global for DebugToolsSwitch {}

pub(crate) fn are_debug_tools_on(cx: &App) -> bool {
    cx.try_global::<DebugToolsSwitch>()
        .is_some_and(|switch| switch.is_on)
}

pub(crate) fn set_debug_tools_on(is_on: bool, cx: &mut App) {
    if are_debug_tools_on(cx) != is_on {
        cx.set_global(DebugToolsSwitch { is_on });
    }
}
