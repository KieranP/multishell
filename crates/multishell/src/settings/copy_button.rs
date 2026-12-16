//! The copy icon beside a value meant to be pasted elsewhere, a tick in its
//! place for a while after a press: the clipboard gives no other sign it took.

use std::time::Duration;

use gpui::{App, ClipboardItem, Context, ElementId, SharedString, Task, Window, prelude::*};

use super::colors::SettingsColors;
use super::controls::colored_symbol_button;
use crate::icons::Icon;
use crate::words::t;

const TICK_SHOWN_FOR: Duration = Duration::from_millis(1200);

#[derive(IntoElement)]
pub(super) struct CopyButton {
    pub(super) text: SharedString,
    pub(super) colors: SettingsColors,
}

/// Holds the wait that hides the tick, which a second press restarts.
#[derive(Default)]
struct CopiedTick(Option<Task<()>>);

impl CopiedTick {
    fn show(&mut self, cx: &mut Context<CopiedTick>) {
        self.0 = Some(cx.spawn(async move |tick, cx| {
            cx.background_executor().timer(TICK_SHOWN_FOR).await;
            let _ = tick.update(cx, |tick, cx| {
                tick.0 = None;
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl RenderOnce for CopyButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let CopyButton { text, colors } = self;
        let state = ElementId::Name(format!("copied-{text}").into());
        let tick = window.use_keyed_state(state, cx, |_, _| CopiedTick::default());
        let (icon, word) = match tick.read(cx).0 {
            Some(_) => (Icon::Checkmark, "copied"),
            None => (Icon::Copy, "copy"),
        };
        let selector = format!("{word}-{text}");
        colored_symbol_button(
            SharedString::from(format!("copy-{text}")),
            icon,
            t!("action-copy-value", value = text.as_str()),
            colors.secondary_text,
        )
        .debug_selector(move || selector.clone())
        .on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
            tick.update(cx, CopiedTick::show);
        })
    }
}
