//! An alert drawn in its window, for Linux, which has none of its own. GPUI's
//! stand-in takes no keys and cannot be taken down from outside.

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, Global, PromptButton,
    PromptResponse, Role, WeakEntity, Window, actions, div, hsla, prelude::*, px,
};

use crate::app::Shortcut;
use crate::components::block_button::{BlockButtonColors, block_button};
use crate::components::screen_reader::read_text;
use crate::components::sheet::{NOTE_SIZE, button_row, sheet_frame, sheet_theme};
use crate::theme::{InterfaceColorKey, InterfaceSection};

const BACKDROP_OPACITY: f32 = 0.3;
const WINDOW_MARGIN: f32 = 20.0;

pub(crate) const KEY_CONTEXT: &str = "DrawnAlert";

actions!(drawn_alert, [ChooseFirst, Cancel]);

/// As AppKit gives an alert's first button and its Cancel.
pub(crate) fn shortcuts() -> Vec<Shortcut> {
    vec![
        ("enter", Box::new(ChooseFirst)),
        ("escape", Box::new(Cancel)),
    ]
}

pub(crate) struct DrawnAlert {
    title: String,
    message: String,
    buttons: Vec<PromptButton>,
    /// The labels of those drawn red.
    red_buttons: Vec<String>,
    focus_handle: FocusHandle,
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
pub(crate) fn init(cx: &mut App) {
    cx.set_prompt_builder(|_, title, message, buttons, handle, window, cx| {
        let alert = cx.new(|cx| DrawnAlert {
            title: title.to_owned(),
            message: message.unwrap_or_default().to_owned(),
            buttons: buttons.to_vec(),
            red_buttons: Vec::new(),
            focus_handle: cx.focus_handle(),
        });
        let drawn = &mut cx.default_global::<DrawnAlerts>().0;
        drawn.retain(|alert| alert.upgrade().is_some());
        drawn.push(alert.downgrade());
        handle.with_view(alert, window, cx)
    });
}

/// Answers the alert titled `title` with its button at `answer`, if it is up.
pub(crate) fn answer(title: &str, answer: usize, cx: &mut App) {
    for alert in titled(title, cx) {
        alert.update(cx, |_, cx| cx.emit(PromptResponse(answer)));
    }
}

/// Draws the buttons of these labels red, on the alert titled `title` if it is up.
pub(crate) fn redden(title: &str, buttons: Vec<String>, cx: &mut App) {
    for alert in titled(title, cx) {
        alert.update(cx, |alert, cx| {
            alert.red_buttons.clone_from(&buttons);
            cx.notify();
        });
    }
}

fn titled(title: &str, cx: &mut App) -> Vec<Entity<DrawnAlert>> {
    let drawn = cx.default_global::<DrawnAlerts>().0.iter();
    let mut drawn: Vec<_> = drawn.filter_map(WeakEntity::upgrade).collect();
    drawn.retain(|alert| alert.read(cx).title == title);
    drawn
}

#[cfg(test)]
pub(crate) fn red_buttons_for_test(title: &str, cx: &mut App) -> Vec<String> {
    let alerts = titled(title, cx);
    alerts
        .iter()
        .flat_map(|alert| alert.read(cx).red_buttons.clone())
        .collect()
}

impl DrawnAlert {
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
        let theme = sheet_theme(window);
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let first_colors = BlockButtonColors {
            background: color(InterfaceColorKey::FieldBackground),
            border: color(InterfaceColorKey::FieldBorder),
            text: color(InterfaceColorKey::Text),
            hovered_text: color(InterfaceColorKey::Text),
        };
        let other_colors = BlockButtonColors {
            text: color(InterfaceColorKey::TextSecondary),
            ..first_colors
        };
        let red = theme.interface_color(InterfaceColorKey::Failed, InterfaceSection::States);
        let red_colors = BlockButtonColors {
            border: red,
            text: red,
            hovered_text: red,
            ..first_colors
        };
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
                let colors = match index {
                    _ if is_red => red_colors,
                    0 => first_colors,
                    _ => other_colors,
                };
                block_button(
                    format!("drawn-alert-button-{index}"),
                    button.label().to_string(),
                    None,
                    colors,
                )
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(PromptResponse(index))))
            });
        let message = read_text("drawn-alert-message", self.message.clone())
            .min_h_0()
            .overflow_y_scroll()
            .text_size(px(NOTE_SIZE))
            .text_color(color(InterfaceColorKey::TextSecondary));
        div()
            .size_full()
            .p(px(WINDOW_MARGIN))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(hsla(0.0, 0.0, 0.0, BACKDROP_OPACITY))
            .occlude()
            .child(
                sheet_frame(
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
                .on_action(cx.listener(|alert, _: &Cancel, _, cx| alert.cancel(cx))),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Empty, Modifiers, PromptLevel, TestAppContext, VisualTestContext};

    use super::*;
    use crate::app::bind_keys_in;
    use crate::spoken::nodes_for_test::SpokenNodes;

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
        let by = |title| answered(true, move |cx| cx.update(|_, cx| answer(title, 1, cx)));

        assert_eq!(by("Sure?"), Some(1));
        assert_eq!(by("Another?"), None);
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
