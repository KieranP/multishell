//! The timers that draw a pane again with nothing new from its program: the cursor's blink, a
//! frame held back, and an image's next frame.

use std::time::Duration;

use gpui::Context;

use super::TerminalPane;

impl TerminalPane {
    /// Called as the pane is drawn. When a timer runs, and why one is kept:
    /// docs/design/terminals/drawing.md, "What a paint costs".
    pub(super) fn follow_blink(&mut self, is_blinking: bool, is_lit: bool, cx: &mut Context<Self>) {
        self.is_cursor_drawn_lit = is_lit;
        if !is_blinking {
            self.blink_timer = None;
        } else if self.blink_timer.is_none() {
            self.blink_timer = Some(cx.spawn(async move |this, cx| {
                while let Ok(Some(left)) = this.update(cx, Self::left_until_blink) {
                    cx.background_executor().timer(left).await;
                }
            }));
        }
    }

    /// `None` once the cursor is to change by a paint of the pane.
    fn left_until_blink(&mut self, cx: &mut Context<Self>) -> Option<Duration> {
        let now = cx.background_executor().now();
        if self.blink.is_lit(now) == self.is_cursor_drawn_lit {
            return Some(self.blink.until_next_change(now));
        }
        if let Some(cursor) = self.composited_cursor.upgrade() {
            self.is_cursor_drawn_lit = !self.is_cursor_drawn_lit;
            cursor.set_shown(self.is_cursor_drawn_lit);
            return Some(self.blink.until_next_change(now));
        }
        self.blink_timer = None;
        cx.notify();
        None
    }

    /// Called as output or a resize may start or end a hold, on whose program
    /// nothing here depends for its end.
    pub(super) fn follow_frame_hold(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let left = self.screen.as_mut().and_then(|it| it.frame_hold_left(now));
        self.frame_hold_timer = left.map(|left| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(left).await;
                let _pane_gone = this.update(cx, |pane, cx| {
                    pane.follow_frame_hold(cx);
                    cx.notify();
                });
            })
        });
    }

    /// Called as the pane is drawn, so a hidden one plays nothing.
    pub(super) fn play_images(&mut self, cx: &mut Context<Self>) {
        let next = self.screen.as_mut().and_then(|screen| {
            let opened_for = screen.opened_for();
            screen.advance_animations(opened_for)
        });
        self.image_timer = next.map(|delay| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _pane_gone = this.update(cx, |_, cx| cx.notify());
            })
        });
    }
}
