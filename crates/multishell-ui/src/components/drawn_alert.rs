//! An alert drawn in its window, for Linux, which has none of its own. GPUI's
//! stand-in takes no keys and cannot be taken down from outside.

use gpui::{
    App, AsyncApp, Axis, Context, Entity, EventEmitter, FocusHandle, Focusable, Global,
    PromptButton, PromptResponse, Role, ScrollHandle, Subscription, WeakEntity, Window, WindowId,
    actions, prelude::*, px,
};

use crate::components::screen_reader::read_text;
use crate::components::scroll_bar::{fitted_under_scroll_bar, scroll_bar};
use crate::components::sheet::{
    NOTE_SIZE, button_row, sheet_button, sheet_color, sheet_frame, sheet_layer, sheet_theme,
};
use crate::components::system_button::SystemButtonStyle;
use crate::key_binding::Shortcut;
use crate::theme::InterfaceColorKey;

pub const KEY_CONTEXT: &str = "DrawnAlert";

actions!(drawn_alert, [ChooseFirst, Cancel]);

/// As AppKit gives an alert's first button and its Cancel.
pub fn shortcuts() -> Vec<Shortcut> {
    vec![
        ("enter", Box::new(ChooseFirst)),
        ("escape", Box::new(Cancel)),
    ]
}

struct DrawnAlert {
    window: WindowId,
    title: String,
    message: String,
    buttons: Vec<PromptButton>,
    /// The labels of those drawn red.
    red_buttons: Vec<String>,
    message_scroll: ScrollHandle,
    focus_handle: FocusHandle,
    /// What was given the keyboard while this was up.
    keyboard_owed_to: Option<FocusHandle>,
    _keyboard_watch: Subscription,
}

impl EventEmitter<PromptResponse> for DrawnAlert {}

impl Focusable for DrawnAlert {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// One may be up in each window.
#[derive(Default)]
struct DrawnAlerts(Vec<WeakEntity<DrawnAlert>>);

impl Global for DrawnAlerts {}

/// Has every alert of the app drawn by this view.
pub fn init(cx: &mut App) {
    cx.set_prompt_builder(|_, title, message, buttons, handle, window, cx| {
        let over = window.window_handle();
        let alert = cx.new(|cx| {
            let focus_handle = cx.focus_handle();
            DrawnAlert {
                window: over.window_id(),
                title: title.to_owned(),
                message: message.unwrap_or_default().to_owned(),
                buttons: buttons.to_vec(),
                red_buttons: Vec::new(),
                message_scroll: ScrollHandle::new(),
                _keyboard_watch: cx.on_focus_out(
                    &focus_handle,
                    window,
                    |alert: &mut DrawnAlert, _, window, cx| {
                        alert.keep_keyboard(window, cx);
                    },
                ),
                focus_handle,
                keyboard_owed_to: None,
            }
        });
        let drawn = &mut cx.default_global::<DrawnAlerts>().0;
        drawn.retain(|alert| alert.upgrade().is_some());
        drawn.push(alert.downgrade());
        // Before `with_view`, whose own answer to this lets go of the alert, and gives the keyboard
        // back to what had it before.
        cx.subscribe(&alert, move |alert, _: &PromptResponse, cx| {
            if let Some(owed) = alert.read(cx).keyboard_owed_to.clone() {
                cx.defer(move |cx| {
                    let _closed = over.update(cx, |_, window, cx| window.focus(&owed, cx));
                });
            }
        })
        .detach();
        handle.with_view(alert, window, cx)
    });
}

/// The alert of one title over one window, as `multishell_platform`'s is on a Mac.
pub struct RaisedAlert {
    window: WindowId,
    title: String,
}

impl RaisedAlert {
    pub fn over(window: &Window, title: &str) -> RaisedAlert {
        RaisedAlert {
            window: window.window_handle().window_id(),
            title: title.to_owned(),
        }
    }

    /// Answers it with its button at `answer`, if it is up.
    pub fn dismiss(&self, answer: usize, cx: &mut AsyncApp) {
        cx.update(|cx| {
            for alert in self.drawn(cx) {
                alert.update(cx, |_, cx| cx.emit(PromptResponse(answer)));
            }
        });
    }

    /// Draws its buttons of these labels red, if it is up.
    pub fn redden(&self, buttons: Vec<String>, cx: &mut App) {
        for alert in self.drawn(cx) {
            alert.update(cx, |alert, cx| {
                alert.red_buttons.clone_from(&buttons);
                cx.notify();
            });
        }
    }

    fn drawn(&self, cx: &mut App) -> Vec<Entity<DrawnAlert>> {
        let mut drawn = titled(&self.title, cx);
        drawn.retain(|alert| alert.read(cx).window == self.window);
        drawn
    }
}

fn titled(title: &str, cx: &mut App) -> Vec<Entity<DrawnAlert>> {
    let drawn = cx.default_global::<DrawnAlerts>().0.iter();
    let mut drawn: Vec<_> = drawn.filter_map(WeakEntity::upgrade).collect();
    drawn.retain(|alert| alert.read(cx).title == title);
    drawn
}

/// As a click on the button, in whichever window the alert is.
#[cfg(any(test, feature = "test-support"))]
pub fn answer_for_test(title: &str, answer: usize, cx: &mut App) {
    for alert in titled(title, cx) {
        alert.update(cx, |_, cx| cx.emit(PromptResponse(answer)));
    }
}

#[cfg(any(test, feature = "test-support"))]
pub fn red_buttons_for_test(title: &str, cx: &mut App) -> Vec<String> {
    let alerts = titled(title, cx);
    alerts
        .iter()
        .flat_map(|alert| alert.read(cx).red_buttons.clone())
        .collect()
}

impl DrawnAlert {
    /// A tab or worktree opened under it takes the keyboard, with which Escape and Enter would go.
    fn keep_keyboard(&mut self, window: &mut Window, cx: &mut Context<DrawnAlert>) {
        let holder = window.focused(cx);
        // A window no longer in front reads as focus lost too.
        if holder.as_ref() == Some(&self.focus_handle) {
            return;
        }
        self.keyboard_owed_to = holder;
        window.focus(&self.focus_handle, cx);
    }

    /// An alert with one button takes Escape for it, as AppKit's does.
    fn cancel(&self, cx: &mut Context<DrawnAlert>) {
        let cancel = self.buttons.iter().position(PromptButton::is_cancel);
        if let Some(index) = cancel.or((self.buttons.len() == 1).then_some(0)) {
            cx.emit(PromptResponse(index));
        }
    }
}

impl Render for DrawnAlert {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = sheet_theme(window, cx);
        let color = |key| sheet_color(theme, key);
        let message_bar = scroll_bar(
            "drawn-alert-scroll-bar",
            Axis::Vertical,
            self.message_scroll.clone(),
            color(InterfaceColorKey::TextSecondary),
            window,
            cx,
        );
        // The first is rightmost, as in every sheet.
        let buttons = self
            .buttons
            .iter()
            .enumerate()
            .rev()
            .map(|(index, button)| {
                let is_red = self
                    .red_buttons
                    .iter()
                    .any(|red| *red == button.label().as_ref());
                let style = match (index, is_red) {
                    (0, true) => SystemButtonStyle::ProminentDestructive,
                    (0, false) => SystemButtonStyle::Prominent,
                    (_, true) => SystemButtonStyle::Destructive,
                    (_, false) => SystemButtonStyle::Plain,
                };
                sheet_button(
                    format!("drawn-alert-button-{index}"),
                    button.label().to_string(),
                    style,
                    theme,
                    window,
                )
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(PromptResponse(index))))
            });
        let message = read_text("drawn-alert-message", self.message.clone())
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.message_scroll)
            .text_size(px(NOTE_SIZE))
            .text_color(color(InterfaceColorKey::TextSecondary));
        let message =
            fitted_under_scroll_bar(message, Some(message_bar)).id("drawn-alert-message-and-bar");
        let alert = sheet_frame(
            self.title.clone(),
            String::new(),
            message,
            button_row(None).children(buttons),
            theme,
        )
        .role(Role::AlertDialog)
        .aria_description(self.message.clone())
        .key_context(KEY_CONTEXT)
        .track_focus(&self.focus_handle)
        .on_action(cx.listener(|_, _: &ChooseFirst, _, cx| cx.emit(PromptResponse(0))))
        .on_action(cx.listener(|alert, _: &Cancel, _, cx| alert.cancel(cx)));
        sheet_layer("drawn-alert-layer", alert, theme)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Empty, Modifiers, PromptLevel, TestAppContext, VisualTestContext};

    use super::*;
    use crate::components::scroll_bar::is_thumb_drawn_for_test;
    use crate::key_binding::bind_keys_in;
    use crate::nodes_for_test::SpokenNodes;

    /// What answering with `act` gives, of Go Ahead and a Cancel, or of an OK alone.
    fn answered(has_cancel: bool, act: impl FnOnce(&mut VisualTestContext)) -> Option<usize> {
        let mut cx = TestAppContext::single();
        cx.update(|cx| {
            init(cx);
            bind_keys_in(KEY_CONTEXT, shortcuts(), cx);
        });
        let window = cx.add_window(|_, _| Empty);
        let buttons = if has_cancel {
            vec![
                PromptButton::new("Go Ahead"),
                PromptButton::cancel("Cancel"),
            ]
        } else {
            vec![PromptButton::Ok("OK".into())]
        };
        let mut answer = window
            .update(&mut cx, |_, window, cx| {
                window.activate_window();
                window.prompt(PromptLevel::Warning, "Sure?", Some("Why."), &buttons, cx)
            })
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), &cx);
        cx.run_until_parked();
        act(&mut cx);
        cx.run_until_parked();
        answer.try_recv().unwrap()
    }

    #[test]
    fn return_takes_the_first_button_and_escape_cancel_or_the_only_one() {
        assert_eq!(
            answered(true, |cx| cx.simulate_keystrokes("enter")),
            Some(0)
        );
        assert_eq!(
            answered(true, |cx| cx.simulate_keystrokes("escape")),
            Some(1)
        );
        assert_eq!(
            answered(false, |cx| cx.simulate_keystrokes("escape")),
            Some(0)
        );
        assert_eq!(answered(true, |_| ()), None);
    }

    #[test]
    fn a_screen_reader_is_given_its_question_and_why_as_it_takes_the_keyboard() {
        let mut read = None;
        answered(true, |cx| read = Some(SpokenNodes::of(cx)));

        let nodes = read.unwrap();
        assert_eq!(nodes.labels("AlertDialog"), ["Sure?"]);
        assert_eq!(nodes.labelled("Sure?")[0].description, "Why.");
        assert_eq!(nodes.labels("Button"), ["Cancel", "Go Ahead"]);
    }

    #[test]
    fn it_is_answered_from_outside_only_by_its_own_title() {
        let by = |title| {
            answered(true, move |cx| {
                let alert = cx.update(|window, _| RaisedAlert::over(window, title));
                alert.dismiss(1, &mut cx.to_async());
            })
        };

        assert_eq!(by("Sure?"), Some(1));
        assert_eq!(by("Another?"), None);
    }

    #[test]
    fn a_message_taller_than_its_window_has_a_scroll_bar_above_its_buttons() {
        const BAR: &str = "drawn-alert-scroll-bar";
        let mut cx = TestAppContext::single();
        cx.update(init);
        let window = cx.add_window(|_, _| Empty);
        let _answer = window
            .update(&mut cx, |_, window, cx| {
                let message = "A long line of it.\n".repeat(200);
                let buttons = [PromptButton::Ok("OK".into())];
                window.prompt(PromptLevel::Warning, "Sure?", Some(&message), &buttons, cx)
            })
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), &cx);
        cx.run_until_parked();

        assert!(is_thumb_drawn_for_test(BAR, &mut cx));
        let bar = cx.debug_bounds(BAR).unwrap();
        let button = cx.debug_bounds("drawn-alert-button-0").unwrap();
        assert!(bar.bottom() <= button.top(), "{bar:?} over {button:?}");
    }

    #[test]
    fn a_click_takes_the_button_under_it() {
        let clicked = answered(true, |cx| {
            let first = cx.debug_bounds("drawn-alert-button-0").unwrap().center();
            cx.simulate_click(first, Modifiers::none());
        });

        assert_eq!(clicked, Some(0));
    }
}
