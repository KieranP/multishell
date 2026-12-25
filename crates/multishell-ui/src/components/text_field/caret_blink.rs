//! A field's caret, lit and dark by turns while the field is drawn with one, on
//! the terminal cursor's timing.

use std::time::Instant;

use gpui::{Context, Task};

use super::TextField;
use crate::cursor_blink::CursorBlink;

pub(super) struct CaretBlink {
    phase: CursorBlink,
    is_shown: bool,
    /// Draws the field again at the next change; `None` while no caret shows.
    timer: Option<Task<()>>,
}

impl CaretBlink {
    pub(super) fn new(now: Instant) -> CaretBlink {
        CaretBlink {
            phase: CursorBlink::new(now),
            is_shown: false,
            timer: None,
        }
    }

    pub(super) fn relight(&mut self, now: Instant) {
        self.phase.relight(now);
    }

    /// Called as the field is drawn, so one out of sight costs nothing; whether
    /// the caret is drawn now.
    pub(super) fn follow_draw(&mut self, is_shown: bool, cx: &mut Context<TextField>) -> bool {
        let now = cx.background_executor().now();
        if is_shown && !self.is_shown {
            self.relight(now);
        }
        self.is_shown = is_shown;
        self.timer = is_shown.then(|| {
            let delay = self.phase.until_next_change(now);
            cx.spawn(async move |field, cx| {
                cx.background_executor().timer(delay).await;
                let _field_gone = field.update(cx, |_, cx| cx.notify());
            })
        });
        is_shown && self.phase.is_lit(now)
    }
}

#[cfg(test)]
impl CaretBlink {
    pub(super) fn is_drawn_at(&self, now: Instant) -> bool {
        self.is_shown && self.phase.is_lit(now)
    }
}
