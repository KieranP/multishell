//! `debug scroll`: the wheel turned over one view as a trackpad turns it, through the window's own
//! dispatch, and how the frames came. No event leaves this process.

use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AsyncApp, Bounds, Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent,
    TouchPhase, Window, point, px,
};
use multishell_core::shared::id::PaneId;
use multishell_daemon::control::{ControlRefusal, ControlReply, ScrollOrder, ScrollTarget};
use serde_json::{Value, json};
use uuid::Uuid;

use super::debug_requests::{milliseconds, without_missing};
use super::file_tab_requests::{FileTabView, bar_refusal, reach_file_tab, refusal_to_show_reached};
use super::json_reply;
use super::main_window_requests::{edge_of, is_window_kept_hidden};
use super::main_window_state::refusal_to_read_in_main_window;
use super::pending_answer::PendingAnswer;
use crate::debug_tools::{FrameTimeSummary, FrameTimer};
use crate::tabs::PanePlace;
use crate::workspace::workspace_window;
use crate::workspace_state::saved_workspace;

/// As often as a trackpad tells of its fingers. Often enough, too, for GPUI to draw a window that
/// is not in front at the display's rate, which it does under a wheel turning 60 times a second.
const TURN_INTERVAL: Duration = Duration::from_millis(8);

pub(super) fn scroll(
    order: &ScrollOrder,
    is_withdrawn: impl Fn() -> bool + 'static,
    pending: PendingAnswer,
    cx: &mut App,
) {
    let (wheel, duration) = match wheel_over(order, cx) {
        Ok(ready) => ready,
        Err(refusal) => {
            return pending.refuse(refusal);
        }
    };
    cx.spawn(async move |cx| {
        let reply = match wheel.turn_for(duration, is_withdrawn, cx).await {
            Ok(scrolled) => json_reply(&scrolled.record()),
            Err(refusal) => ControlReply::refused(refusal),
        };
        pending.answer(reply);
    })
    .detach();
}

fn wheel_over(order: &ScrollOrder, cx: &mut App) -> Result<(Wheel, Duration), ControlRefusal> {
    let duration = order
        .duration()
        .ok_or_else(|| invalid("seconds", order.seconds))?;
    if !order.is_speed_usable() {
        return Err(invalid("speed", order.points_per_second));
    }
    // Never shown, so no display asks it for a frame.
    if is_window_kept_hidden() {
        return Err(ControlRefusal::NoWindow {});
    }
    if let Some(refusal) = refusal_to_read_in_main_window(cx) {
        return Err(refusal);
    }
    let position = middle_of(order.target, cx)?;
    let window = workspace_window(cx).ok_or(ControlRefusal::NoWindow {})?;
    let wheel = Wheel {
        window: window.into(),
        position,
        points_per_second: order.points_per_second as f32,
    };
    Ok((wheel, duration))
}

fn invalid(key: &str, value: f64) -> ControlRefusal {
    ControlRefusal::InvalidValue {
        key: key.to_owned(),
        value: value.to_string(),
    }
}

fn middle_of(target: ScrollTarget, cx: &mut App) -> Result<Point<Pixels>, ControlRefusal> {
    match target {
        ScrollTarget::Panel { panel } => workspace_window(cx)
            .ok_or(ControlRefusal::NoWindow {})?
            .update(cx, |workspace, window, cx| {
                workspace.middle_of_panel(edge_of(panel), window, cx)
            })
            .map_err(|_| ControlRefusal::NoWindow {})?
            .ok_or(ControlRefusal::FilesPanelListsNoFiles {}),
        ScrollTarget::Tab { id } => rows_of_tab(id, cx).map(|rows| rows.center()),
        ScrollTarget::Pane { id } => drawn_pane(id, cx).map(|pane| pane.center()),
    }
}

fn rows_of_tab(id: Uuid, cx: &mut App) -> Result<Bounds<Pixels>, ControlRefusal> {
    let reached = reach_file_tab(id, cx)?;
    if let Some(refusal) = refusal_to_show_reached(id, &reached, cx) {
        return Err(refusal);
    }
    let view = workspace_window(cx)
        .ok_or(ControlRefusal::NoWindow {})?
        .update(cx, |workspace, _, cx| reached.view(workspace, cx))
        .map_err(|_| ControlRefusal::NoWindow {})?;
    let rows = match view {
        // The area settles a view for the tab on the next change; the helper asks again.
        None => return Err(ControlRefusal::FileTabNotRead { id }),
        Some(FileTabView::File(view)) => view.read(cx).rows_on_screen(cx),
        Some(FileTabView::AllChanges(view)) => view.read(cx).rows_on_screen(),
    };
    rows.map_err(|refusal| bar_refusal(refusal, id))
}

fn drawn_pane(id: Uuid, cx: &App) -> Result<Bounds<Pixels>, ControlRefusal> {
    let window = workspace_window(cx).ok_or(ControlRefusal::NoWindow {})?;
    let workspace = window.read(cx).map_err(|_| ControlRefusal::NoWindow {})?;
    match workspace.place_of_pane(PaneId::from_uuid(id), cx) {
        PanePlace::Shown(Some(bounds)) => Ok(bounds),
        PanePlace::Shown(None) => Err(ControlRefusal::PaneNotLive { id }),
        PanePlace::OffScreen => Err(saved_workspace(cx)
            .and_then(|saved| saved.tab_owning(PaneId::from_uuid(id)))
            .map_or(ControlRefusal::NoPane { id }, |tab| {
                ControlRefusal::TabNotShown { id: tab.id.uuid() }
            })),
        PanePlace::Nowhere => Err(ControlRefusal::NoPane { id }),
    }
}

/// What a scroll did, as the helper prints it.
struct Scrolled {
    lasted: Duration,
    turns: usize,
    frame_times: Vec<Duration>,
    /// Between two of the display's refreshes, at the fastest it goes.
    refresh: Option<Duration>,
}

impl Scrolled {
    fn record(self) -> Value {
        let frames = self.frame_times.len();
        let summary = FrameTimeSummary::of(self.frame_times, self.refresh);
        without_missing(json!({
            "seconds": self.lasted.as_secs_f64(),
            "turns": self.turns,
            "frames": frames,
            "refreshMilliseconds": self.refresh.map(milliseconds),
            "missedRefreshes": summary.as_ref().and_then(|summary| summary.missed_refreshes),
            "frameMilliseconds": summary.map(|summary| {
                json!({
                    "median": milliseconds(summary.median),
                    "percentile95": milliseconds(summary.percentile_95),
                    "worst": milliseconds(summary.worst),
                })
            }),
        }))
    }
}

struct Wheel {
    /// Untyped, so a view that hears the wheel may update the window's root.
    window: AnyWindowHandle,
    position: Point<Pixels>,
    points_per_second: f32,
}

impl Wheel {
    async fn turn_for(
        &self,
        duration: Duration,
        is_withdrawn: impl Fn() -> bool,
        cx: &mut AsyncApp,
    ) -> Result<Scrolled, ControlRefusal> {
        let timer = self.in_window(cx, FrameTimer::start)?;
        self.turn(TouchPhase::Started, Duration::ZERO, cx)?;
        let began_at = cx.background_executor().now();
        let mut last_turn_at = began_at;
        let mut turns = 0;
        let lasted = loop {
            cx.background_executor().timer(TURN_INTERVAL).await;
            let now = cx.background_executor().now();
            let lasted = now.saturating_duration_since(began_at);
            if lasted >= duration || is_withdrawn() {
                break lasted;
            }
            // By the clock, so one held up by a slow frame makes up for it,
            // as a finger goes on moving meanwhile.
            let since_last = now.saturating_duration_since(last_turn_at);
            self.turn(TouchPhase::Moved, since_last, cx)?;
            last_turn_at = now;
            turns += 1;
        };
        self.turn(TouchPhase::Ended, Duration::ZERO, cx)?;
        let refresh = self.in_window(cx, |window, cx| window.refresh_interval(cx))?;
        // Covered midway, the window drew only some of it.
        if let Some(refusal) = cx.update(refusal_to_read_in_main_window) {
            return Err(refusal);
        }
        let frame_times = timer.stop().ok_or(ControlRefusal::WindowCovered {})?;
        Ok(Scrolled {
            lasted,
            turns,
            frame_times,
            refresh,
        })
    }

    fn turn(
        &self,
        phase: TouchPhase,
        moved_for: Duration,
        cx: &mut AsyncApp,
    ) -> Result<(), ControlRefusal> {
        // The content goes up as the view goes down.
        let y = -self.points_per_second * moved_for.as_secs_f32();
        let turned = ScrollEvent {
            position: self.position,
            delta: ScrollDelta::Pixels(point(px(0.0), px(y))),
            touch_phase: phase,
            ..ScrollEvent::default()
        };
        self.in_window(cx, |window, cx| {
            window.dispatch_event(PlatformInput::Scroll(turned), cx);
        })
    }

    fn in_window<Answer>(
        &self,
        cx: &mut AsyncApp,
        act: impl FnOnce(&mut Window, &mut App) -> Answer,
    ) -> Result<Answer, ControlRefusal> {
        cx.update(|cx| self.window.update(cx, |_, window, cx| act(window, cx)))
            .map_err(|_| ControlRefusal::NoWindow {})
    }
}

#[cfg(test)]
mod tests;
