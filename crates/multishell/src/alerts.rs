//! The alerts that only tell, over any window.

use gpui::{App, PromptButton, PromptLevel, Window};

use crate::alert_words::AlertWords;
use crate::presentations::PresentationKind;
use crate::prompts::{Prompt, raise};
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
    let alert = Prompt {
        kind: PresentationKind::Alert,
        level,
        words: AlertWords {
            title: title.to_owned(),
            message: message.to_owned(),
        },
        buttons: vec![PromptButton::Ok(t!("action-ok").into())],
        is_destructive: false,
    };
    let (_, answer) = raise(alert, window, cx);
    async move {
        let _answered_or_taken_down = answer.await;
    }
}
