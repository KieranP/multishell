//! The alerts that only tell, over any window, those that wait for one to open, and those kept
//! from one to answer a helper's request. See docs/design/agents/command-line.md.

use gpui::{AnyWindowHandle, App, AsyncApp, Global, PromptButton, PromptLevel, Window};
use multishell_platform::open_url;

use crate::dialogs::alert_words::{AlertWords, link_not_opened};
use crate::dialogs::presentations::PresentationKind;
use crate::dialogs::prompts::{Prompt, raise};
use crate::settings;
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
fn hold_for_request(words: &AlertWords, cx: &mut App) -> bool {
    let held = cx.default_global::<AlertsHeldForRequest>().0.as_mut();
    held.map(|held| held.push(words.clone())).is_some()
}

/// Alerts raised before the workspace window opened, oldest first.
#[derive(Default)]
struct AlertsBeforeWindow(Vec<AlertWords>);

impl Global for AlertsBeforeWindow {}

/// An alert about what the workspace window shows, over it; one raised before
/// that window opens waits for it.
pub(crate) fn alert_in_main_window(words: &AlertWords, cx: &mut App) {
    raise_over(main_window, words, cx);
}

/// Over `asked_from`, or the workspace window where that one has closed since.
pub(crate) fn alert_where_asked(asked_from: AnyWindowHandle, words: &AlertWords, cx: &AsyncApp) {
    cx.update(|cx| {
        if show_over(asked_from, words, cx).is_none() {
            alert_in_main_window(words, cx);
        }
    });
}

/// An alert over the window in front, whose click may have caused it.
pub(crate) fn alert(words: &AlertWords, cx: &mut App) {
    raise_over(window_in_front, words, cx);
}

/// In the app the desktop opens it with, or an alert where none did.
pub(crate) fn open_link(url: &str, cx: &mut App) {
    if !open_url(url, cx) {
        alert(&link_not_opened(url), cx);
    }
}

fn raise_over(window: fn(&App) -> Option<AnyWindowHandle>, words: &AlertWords, cx: &mut App) {
    if hold_for_request(words, cx) {
        return;
    }
    if workspace_window(cx).is_none() {
        let waiting = cx.default_global::<AlertsBeforeWindow>();
        return waiting.0.push(words.clone());
    }
    // A click's handler holds the window, which cannot be asked again until it ends.
    let words = words.clone();
    cx.defer(move |cx| {
        if let Some(window) = window(cx) {
            drop(show_over(window, &words, cx));
        }
    });
}

fn main_window(cx: &App) -> Option<AnyWindowHandle> {
    workspace_window(cx).map(AnyWindowHandle::from)
}

/// Settings while it has the keyboard, else the workspace window.
fn window_in_front(cx: &App) -> Option<AnyWindowHandle> {
    if settings::is_in_front(cx) {
        cx.active_window()
    } else {
        main_window(cx)
    }
}

fn show_over(
    window: AnyWindowHandle,
    words: &AlertWords,
    cx: &mut App,
) -> Option<impl Future<Output = ()> + use<>> {
    window
        .update(cx, |_, window, cx| show_alert(words, window, cx))
        .ok()
}

#[cfg(test)]
pub(crate) fn alerts_before_window_for_test(cx: &App) -> Vec<AlertWords> {
    cx.try_global::<AlertsBeforeWindow>()
        .map(|waiting| waiting.0.clone())
        .unwrap_or_default()
}

pub(crate) fn show_alerts_before_window(cx: &mut App) {
    for words in std::mem::take(&mut cx.default_global::<AlertsBeforeWindow>().0) {
        drop(alert_until_answered(&words, cx));
    }
}

/// Over the workspace window, with what its answer arrives on.
pub(crate) fn alert_until_answered(
    words: &AlertWords,
    cx: &mut App,
) -> Option<impl Future<Output = ()> + use<>> {
    show_over(main_window(cx)?, words, cx)
}

/// Ends once the alert is put away; a caller with nothing to wait for drops it.
pub(crate) fn show_alert(
    words: &AlertWords,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = ()> + use<> {
    tell_at(PromptLevel::Warning, words, window, cx)
}

/// As `show_alert`, for what is no warning.
pub(crate) fn tell(
    words: &AlertWords,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = ()> + use<> {
    tell_at(PromptLevel::Info, words, window, cx)
}

fn tell_at(
    level: PromptLevel,
    words: &AlertWords,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = ()> + use<> {
    let alert = Prompt {
        kind: PresentationKind::Alert,
        level,
        words: words.clone(),
        buttons: vec![PromptButton::Ok(t!("action-ok").into())],
        is_destructive: false,
    };
    let (_, answer) = raise(alert, window, cx);
    async move {
        let _answered_or_taken_down = answer.await;
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::workspace::tests::{show_window_in, store_with_one_project, window_over};
    use crate::workspace_state::set_store_for_test;

    #[test]
    fn alerts_raised_before_the_window_opens_are_shown_one_after_another() {
        let (_folder, store) = store_with_one_project();
        let words = |title: &str| AlertWords::new(title.to_owned(), "Why.".to_owned());
        let mut cx = TestAppContext::single();
        cx.update(|cx| {
            alert_in_main_window(&words("first"), cx);
            alert_in_main_window(&words("second"), cx);
        });
        cx.update(|cx| set_store_for_test(store, cx));
        show_window_in(&mut cx);
        cx.update(show_alerts_before_window);
        cx.run_until_parked();

        let mut titles = Vec::new();
        while let Some((title, _)) = cx.pending_prompt() {
            titles.push(title);
            cx.simulate_prompt_answer("OK");
            cx.run_until_parked();
        }

        assert_eq!(titles, ["first", "second"]);
    }

    #[test]
    fn settings_is_the_window_in_front_only_while_it_has_the_keyboard() {
        let (_folder, store) = store_with_one_project();
        let (mut cx, workspace) = window_over(store);
        cx.update(|cx| {
            settings::show(None, cx);
        });
        cx.run_until_parked();
        let settings_window = cx
            .windows()
            .into_iter()
            .find(|window| *window != AnyWindowHandle::from(workspace))
            .unwrap();
        let in_front_of = |window: AnyWindowHandle, cx: &mut TestAppContext| {
            window
                .update(cx, |_, window, _| window.activate_window())
                .unwrap();
            cx.run_until_parked();
            cx.read(window_in_front)
        };

        assert_eq!(in_front_of(settings_window, &mut cx), Some(settings_window));
        assert_eq!(
            in_front_of(workspace.into(), &mut cx),
            Some(workspace.into())
        );

        in_front_of(settings_window, &mut cx);
        cx.update(settings::close);
        cx.run_until_parked();
        assert_eq!(cx.read(window_in_front), Some(workspace.into()));
    }
}
