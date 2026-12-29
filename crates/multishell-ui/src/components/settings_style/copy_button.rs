//! The copy icon beside a value meant to be pasted elsewhere, a tick in its
//! place for a while after a press: the clipboard gives no other sign it took.

use std::time::Duration;

use gpui::{App, Context, ElementId, SharedString, Task, Window, prelude::*};

use super::colors::SettingsColors;
use super::controls::{BUTTON_GLYPH_SIZE, sized_glyph_button};
use crate::clipboard::copy_text;
use crate::icons::Icon;

const COPY_GLYPH_SIZE: f32 = 17.0;
const TICK_SHOWN_FOR: Duration = Duration::from_millis(1200);

#[derive(IntoElement)]
pub struct CopyButton {
    pub text: SharedString,
    pub label: SharedString,
    pub colors: SettingsColors,
}

/// Holds the wait that hides the tick, which a second press restarts.
#[derive(Default)]
struct CopiedTick(Option<Task<()>>);

impl CopiedTick {
    fn show(&mut self, cx: &mut Context<CopiedTick>) {
        self.0 = Some(cx.spawn(async move |tick, cx| {
            cx.background_executor().timer(TICK_SHOWN_FOR).await;
            let _button_gone = tick.update(cx, |tick, cx| {
                tick.0 = None;
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl RenderOnce for CopyButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let CopyButton {
            text,
            label,
            colors,
        } = self;
        let state = ElementId::Name(format!("copied-{text}").into());
        let tick = window.use_keyed_state(state, cx, |_, _| CopiedTick::default());
        let (icon, glyph_size, word) = match tick.read(cx).0 {
            Some(_) => (Icon::Checkmark, BUTTON_GLYPH_SIZE, "copied"),
            None => (Icon::Copy, COPY_GLYPH_SIZE, "copy"),
        };
        let selector = format!("{word}-{text}");
        sized_glyph_button(
            SharedString::from(format!("copy-{text}")),
            icon,
            glyph_size,
            label,
            colors,
        )
        .debug_selector(move || selector)
        .on_click(move |_, _, cx| {
            copy_text(text.to_string(), cx);
            tick.update(cx, CopiedTick::show);
        })
    }
}
