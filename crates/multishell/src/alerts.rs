//! The alerts that only tell, over any window, and those kept from one to answer
//! a helper's request. See Docs/design/agents/command-line.md.

use gpui::{App, Global, PromptButton, PromptLevel, Window};

use crate::alert_words::AlertWords;
use crate::presentations::PresentationKind;
use crate::prompts::{Prompt, raise};
use crate::words::t;
use crate::workspace::{Workspace, workspace_window};

/// Alerts raised while a request is answered, newest last; `None` the rest of
/// the time, when each goes up in a window.
#[derive(Default)]
struct AlertsHeldForRequest(Option<Vec<AlertWords>>);

impl Global for AlertsHeldForRequest {}

/// What `act` returns, or its newest alert, none shown; one raised later goes up
/// as a click's. Its panes are made now, as that finds an agent not installed.
pub(crate) fn outcome_or_newest_alert<T>(
    act: impl FnOnce(&mut App) -> T,
    cx: &mut App,
) -> Result<T, AlertWords> {
    cx.default_global::<AlertsHeldForRequest>().0 = Some(Vec::new());
    let outcome = act(cx);
    if let Some(window) = workspace_window(cx) {
        let _closed = window.update(cx, Workspace::open_panes_now);
    }
    let held = cx.global_mut::<AlertsHeldForRequest>().0.take();
    match held.and_then(|mut alerts| alerts.pop()) {
        Some(newest) => Err(newest),
        None => Ok(outcome),
    }
}

/// `false` where no request is being answered, so the alert is to be shown.
pub(crate) fn hold_for_request(words: &AlertWords, cx: &mut App) -> bool {
    let held = cx.default_global::<AlertsHeldForRequest>().0.as_mut();
    held.map(|held| held.push(words.clone())).is_some()
}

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
