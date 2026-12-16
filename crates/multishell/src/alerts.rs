//! The alerts that only tell, over any window.

use gpui::{App, PromptButton, PromptLevel, Window};

use crate::words::t;

/// Ends once the alert is put away; a caller with nothing to wait for drops it.
pub(crate) fn show_alert(
    title: &str,
    message: &str,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = ()> + use<> {
    tell_at(PromptLevel::Warning, title, message, window, cx)
}

/// As `show_alert`, for what is no warning.
pub(crate) fn tell(
    title: &str,
    message: &str,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = ()> + use<> {
    tell_at(PromptLevel::Info, title, message, window, cx)
}

fn tell_at(
    level: PromptLevel,
    title: &str,
    message: &str,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = ()> + use<> {
    let ok = PromptButton::Ok(t!("action-ok").into());
    let answer = window.prompt(level, title, Some(message), &[ok], cx);
    async move {
        let _answered_or_closed = answer.await;
    }
}
