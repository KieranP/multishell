//! The copy icon beside a value meant to be pasted elsewhere, a tick in its
//! place for a while after a press: the clipboard gives no other sign it took.

use std::time::Duration;

use gpui::{App, Context, ElementId, SharedString, Task, Window, prelude::*};

use super::colors::SettingsColors;
use super::controls::{SYMBOL_GLYPH_SIZE, sized_symbol_button};
use crate::clipboard::copy_text;
use crate::icons::Icon;
use crate::words::t;

const COPY_GLYPH_SIZE: f32 = 17.0;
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
        let (icon, glyph_size, word) = match tick.read(cx).0 {
            Some(_) => (Icon::Checkmark, SYMBOL_GLYPH_SIZE, "copied"),
            None => (Icon::Copy, COPY_GLYPH_SIZE, "copy"),
        };
        let selector = format!("{word}-{text}");
        sized_symbol_button(
            SharedString::from(format!("copy-{text}")),
            icon,
            glyph_size,
            t!("action-copy-value", value = text.as_str()),
            colors,
        )
        .debug_selector(move || selector.clone())
        .on_click(move |_, _, cx| {
            copy_text(text.to_string(), cx);
            tick.update(cx, CopiedTick::show);
        })
    }
}
