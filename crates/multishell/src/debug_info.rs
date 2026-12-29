//! Debug Info, over the panes: what View > Enable Debug Tools measured, over the
//! last minute to fifteen. See docs/design/debug-tools.md.

mod app_activity_rows;
mod chart;
mod chart_points;
mod cli_activity_rows;
mod figure_text;
mod memory_rows;
mod metric;
mod metric_text;
mod process_tree;
mod quick_stats;
mod range;
mod sidebar_quick_stats;
mod smoothness;
mod table;
mod table_rows;
mod table_sort;
mod tables;
mod thread_rows;
mod tile;
mod timeline;
mod timeline_slot;

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Axis, Context, Div, FocusHandle, Focusable, IntoElement, Render, Role, ScrollHandle,
    Stateful, Subscription, Window, div, prelude::*, px,
};
use multishell_platform::written_moment_to_the_second;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::cover_header::cover_header;
use multishell_ui::components::keyboard_control::KeyboardView;
use multishell_ui::components::scroll_bar::scroll_bar;
use multishell_ui::components::segmented_control::{
    Segment, SegmentedControlColors, segmented_control,
};
use multishell_ui::components::title_bar::TitleBarElement;
use multishell_ui::metrics::Metrics;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use crate::debug_tools::{
    SampleLanded, are_debug_tools_on, is_paused, pause, resume, shown_memory_table, shown_samples,
};
use crate::detail_cover::{DetailCover, cover_detail, dismiss_cover};
use crate::words::t;
pub(crate) use sidebar_quick_stats::SidebarQuickStats;

use chart::TileChart;
use metric::DebugMetric;
use range::DebugRange;
use table::TableLook;
use tables::DebugTables;
use tile::{TILE_GAP, TileGridLayout, TileLook, debug_tile};
use timeline::DebugTimeline;

const PANEL_PADDING: f32 = 14.0;
/// Between the tiles and each table.
const BLOCK_GAP: f32 = 14.0;
const SCROLL_BAR: &str = "debug-info-scroll-bar";

pub(crate) struct DebugInfoView {
    range: DebugRange,
    /// Worked out once a sample, not at each draw, as every pointer move draws.
    timeline: DebugTimeline,
    charts: Vec<TileChart>,
    tables: DebugTables,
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
    dismiss_cover(DetailCover::DebugInfo, cx);
}

impl DebugInfoView {
    pub(crate) fn new(cx: &mut Context<DebugInfoView>) -> DebugInfoView {
        let samples = cx.observe_global::<SampleLanded>(|view, cx| {
            if !is_paused(cx) {
                view.read_samples(cx);
                view.read_memory(cx);
            }
        });
        let range = DebugRange::default();
        let mut view = DebugInfoView {
            range,
            timeline: DebugTimeline::new(&[], range),
            charts: Vec::new(),
            tables: DebugTables::new(),
            hovered: None,
            width: 0.0,
            scroll: ScrollHandle::new(),
            focus_handle: cx.focus_handle(),
            _samples: samples,
        };
        view.read_samples(cx);
        view.read_memory_once_the_window_is_free(cx);
        view
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    fn read_samples(&mut self, cx: &mut Context<DebugInfoView>) {
        let samples = shown_samples(self.range.sample_count(), cx);
        self.timeline = DebugTimeline::new(&samples, self.range);
        self.tables.read_samples(&samples, cx);
        let stalled_slots: Rc<[Range<usize>]> = self.timeline.stalled_slots().into();
        self.charts = DebugMetric::ALL
            .iter()
            .copied()
            .map(|metric| TileChart {
                metric,
                points: self.timeline.points(metric).into(),
                stalled_slots: stalled_slots.clone(),
            })
            .collect();
        cx.notify();
    }

    fn read_memory(&mut self, cx: &mut Context<DebugInfoView>) {
        self.tables.show_memory(shown_memory_table(cx));
        cx.notify();
    }

    /// The table reads the window's panes, which nothing can while the window
    /// answers a click or opens the panel.
    fn read_memory_once_the_window_is_free(&self, cx: &mut Context<DebugInfoView>) {
        let view = cx.weak_entity();
        cx.defer(move |cx| {
            let _shut = view.update(cx, DebugInfoView::read_memory);
        });
    }

    fn set_range(&mut self, range: DebugRange, cx: &mut Context<DebugInfoView>) {
        if self.range != range {
            self.range = range;
            self.hovered = None;
            self.read_samples(cx);
        }
    }

    fn toggle_pause(&mut self, cx: &mut Context<DebugInfoView>) {
        if is_paused(cx) {
            resume(cx);
            self.read_memory_once_the_window_is_free(cx);
        } else {
            pause(self.tables.memory_table().cloned(), cx);
        }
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
            .iter()
            .copied()
            .map(|range| Segment {
                label: range.title().into(),
                is_chosen: range == self.range,
                on_click: Box::new(cx.listener(move |view, _, _, cx| view.set_range(range, cx))),
            })
            .collect();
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

    /// The tiles' and each table's.
    fn blocks_width(&self) -> f32 {
        self.width - PANEL_PADDING * 2.0
    }

    fn tiles(&self, theme: &'static Theme, metrics: Metrics, cx: &Context<DebugInfoView>) -> Div {
        let hovered_slot = self.hovered.map(|hovered| hovered.slot);
        let hovered_time = self
            .timeline
            .slot(hovered_slot)
            .map(|slot| written_moment_to_the_second(slot.started_at));
        let look = TileLook {
            layout: TileGridLayout::for_width(self.blocks_width(), metrics),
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
        let table_look = TableLook {
            theme,
            metrics,
            width: self.blocks_width(),
        };
        let content = div()
            .id("debug-info-content")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap(px(BLOCK_GAP))
            .p(px(PANEL_PADDING))
            .child(self.tiles(theme, metrics, cx).flex_none())
            .children(self.tables.drawn(self.range, table_look, &cx.entity()));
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
            .moves_tab_on()
            .takes_keyboard_as_controls_are_pressed(&self.focus_handle)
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
