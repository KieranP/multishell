//! Debug Info, over the panes: what View > Enable Debug Tools measured, over the
//! last minute to fifteen. See Docs/design/debug-tools.md.

mod chart;
mod chart_points;
mod figure_text;
mod metric;
mod metric_text;
mod range;
mod smoothness;
mod tile;
mod timeline;
mod timeline_slot;

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Axis, Context, Div, FocusHandle, Focusable, IntoElement, Render, Role, ScrollHandle,
    Stateful, Subscription, Window, div, prelude::*, px,
};

use crate::appearance::Appearance;
use crate::components::cover_header::cover_header;
use crate::components::scroll_bar::scroll_bar;
use crate::components::segmented_control::{Segment, SegmentedControlColors, segmented_control};
use crate::components::title_bar::TitleBarElement;
use crate::debug_tools::{SampleLanded, are_debug_tools_on, is_paused, set_paused, shown_samples};
use crate::detail_cover::{DetailCover, cover_detail, take_down};
use crate::local_time::clock_text_with_seconds;
use crate::metrics::Metrics;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use chart::TileChart;
use metric::DebugMetric;
use range::DebugRange;
use tile::{TILE_GAP, TileGridLayout, TileLook, debug_tile};
use timeline::DebugTimeline;

const PANEL_PADDING: f32 = 14.0;
const SCROLL_BAR: &str = "debug-info-scroll-bar";

pub(crate) struct DebugInfoView {
    range: DebugRange,
    /// Worked out once a sample, not at each draw, as every pointer move draws.
    timeline: DebugTimeline,
    charts: Vec<TileChart>,
    hovered: Option<HoveredSlot>,
    width: f32,
    scroll: ScrollHandle,
    focus_handle: FocusHandle,
    _samples: Subscription,
}

/// One pointer line runs down every chart; the one it is over says when it left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HoveredSlot {
    chart: DebugMetric,
    slot: usize,
}

/// Nothing to show while the tools are off.
pub(crate) fn show_debug_info(cx: &mut App) {
    if are_debug_tools_on(cx) {
        cover_detail(DetailCover::DebugInfo, cx);
    }
}

pub(crate) fn hide_debug_info(cx: &mut App) {
    take_down(DetailCover::DebugInfo, cx);
}

impl DebugInfoView {
    pub(crate) fn new(cx: &mut Context<DebugInfoView>) -> DebugInfoView {
        let samples = cx.observe_global::<SampleLanded>(|view, cx| {
            if !is_paused(cx) {
                view.read_samples(cx);
            }
        });
        let range = DebugRange::default();
        let mut view = DebugInfoView {
            range,
            timeline: DebugTimeline::new(&[], range),
            charts: Vec::new(),
            hovered: None,
            width: 0.0,
            scroll: ScrollHandle::new(),
            focus_handle: cx.focus_handle(),
            _samples: samples,
        };
        view.read_samples(cx);
        view
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    fn read_samples(&mut self, cx: &mut Context<DebugInfoView>) {
        self.timeline =
            DebugTimeline::new(&shown_samples(self.range.sample_count(), cx), self.range);
        let stalled_slots: Rc<[Range<usize>]> = self.timeline.stalled_slots().into();
        self.charts = DebugMetric::ALL
            .map(|metric| TileChart {
                metric,
                points: self.timeline.points(metric).into(),
                stalled_slots: stalled_slots.clone(),
            })
            .into();
        cx.notify();
    }

    fn set_range(&mut self, range: DebugRange, cx: &mut Context<DebugInfoView>) {
        if self.range != range {
            self.range = range;
            self.hovered = None;
            self.read_samples(cx);
        }
    }

    fn toggle_pause(&mut self, cx: &mut Context<DebugInfoView>) {
        set_paused(!is_paused(cx), cx);
        self.read_samples(cx);
    }

    fn follow_pointer(
        &mut self,
        chart: DebugMetric,
        slot: Option<usize>,
        cx: &mut Context<DebugInfoView>,
    ) {
        let hovered = match slot {
            Some(slot) => Some(HoveredSlot { chart, slot }),
            None if self.hovered.is_some_and(|hovered| hovered.chart == chart) => None,
            None => return,
        };
        if self.hovered != hovered {
            self.hovered = hovered;
            cx.notify();
        }
    }

    fn header(
        &self,
        theme: &Theme,
        metrics: Metrics,
        cx: &Context<DebugInfoView>,
    ) -> Stateful<Div> {
        let summary_color = if self.timeline.has_stalls() {
            theme.interface_color(InterfaceColorKey::Stall, InterfaceSection::DebugInfo)
        } else {
            theme.interface_color(InterfaceColorKey::TextTertiary, InterfaceSection::Header)
        };
        let ranges = DebugRange::ALL
            .map(|range| Segment {
                label: range.title().into(),
                is_chosen: range == self.range,
                on_click: Box::new(cx.listener(move |view, _, _, cx| view.set_range(range, cx))),
            })
            .into();
        let pause = Segment {
            label: t!("debug-pause").into(),
            is_chosen: is_paused(cx),
            on_click: Box::new(cx.listener(|view, _, _, cx| view.toggle_pause(cx))),
        };
        let well = |id, segments| {
            let colors = SegmentedControlColors::of(theme, InterfaceSection::Header);
            div()
                .id(id)
                .keeps_clicks_from_title_bar()
                .flex_none()
                .child(segmented_control(
                    id,
                    segments,
                    metrics.caption(),
                    colors,
                    false,
                ))
        };
        cover_header(
            "debug-info-header",
            t!("debug-title"),
            self.timeline.stall_summary(),
            summary_color,
            theme,
            metrics,
        )
        .child(
            well("debug-range", ranges)
                .role(Role::RadioGroup)
                .aria_label(t!("debug-range")),
        )
        .child(well("debug-pause", vec![pause]))
    }

    fn tiles(&self, theme: &'static Theme, metrics: Metrics, cx: &Context<DebugInfoView>) -> Div {
        let hovered_slot = self.hovered.map(|hovered| hovered.slot);
        let hovered_time = self
            .timeline
            .slot(hovered_slot)
            .map(|slot| clock_text_with_seconds(slot.started_at));
        let look = TileLook {
            layout: TileGridLayout::for_width(self.width - PANEL_PADDING * 2.0, metrics),
            timeline: &self.timeline,
            hovered_slot,
            hovered_time: hovered_time.as_deref(),
            theme,
            metrics,
        };
        let view = cx.entity();
        let rows = self.charts.chunks(look.layout.column_count).map(|charts| {
            let tiles = charts.iter().map(|chart| {
                let (metric, view) = (chart.metric, view.clone());
                debug_tile(chart.clone(), look, move |slot, cx| {
                    view.update(cx, |view, cx| view.follow_pointer(metric, slot, cx));
                })
            });
            div().flex().flex_row().gap(px(TILE_GAP)).children(tiles)
        });
        div().flex().flex_col().gap(px(TILE_GAP)).children(rows)
    }
}

impl Focusable for DebugInfoView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for DebugInfoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<DebugInfoView>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let color = |key| theme.interface_color(key, InterfaceSection::DebugInfo);
        let content = div()
            .id("debug-info-content")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(PANEL_PADDING))
            .child(self.tiles(theme, metrics, cx));
        let bar = scroll_bar(
            SCROLL_BAR,
            Axis::Vertical,
            self.scroll.clone(),
            color(InterfaceColorKey::TextTertiary),
            window,
            cx,
        );
        div()
            .track_focus(&self.focus_handle)
            .debug_selector(|| "debug-info".to_owned())
            .flex()
            .flex_col()
            .size_full()
            .bg(color(InterfaceColorKey::Background))
            .child(self.header(theme, metrics, cx))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(content)
                    .child(bar),
            )
    }
}

#[cfg(test)]
mod tests;
