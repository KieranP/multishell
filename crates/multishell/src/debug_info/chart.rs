//! One tile's chart as drawn: stalls shaded behind its bars, bands or line, and
//! the pointer's line over them.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    Bounds, Corners, DispatchPhase, HitboxBehavior, Hsla, IntoElement, MouseExitEvent,
    MouseMoveEvent, PathBuilder, Pixels, Window, canvas, fill, point, px, size,
};
use multishell_ui::metrics::HAIRLINE_THICKNESS;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::chart_points::{ChartEdge, ChartPoint, placed_segments, slot_at, slot_middle};
use super::metric::{DebugMetric, DebugSeries};

const STALL_OPACITY: f32 = 0.18;
const BAND_OPACITY: f32 = 0.85;
const AREA_OPACITY: f32 = 0.15;
const LINE_WIDTH: f32 = 1.5;
const BAR_GAP: f32 = 1.0;
const BAR_CORNER_RADIUS: f32 = 1.5;
/// A stall a slot narrower than this holds is still seen.
const SHORTEST_STALL: f32 = 2.0;
const POINTER_WIDTH: f32 = 1.0;

/// What a chart draws, kept between samples as each pointer move draws it again.
#[derive(Clone)]
pub(super) struct TileChart {
    pub(super) metric: DebugMetric,
    pub(super) points: Rc<[Option<ChartPoint>]>,
    /// Every tile's alike, so a stall lines up with what ran beside it.
    pub(super) stalled_slots: Rc<[Range<usize>]>,
}

pub(super) fn series_color(series: DebugSeries, theme: &Theme) -> Hsla {
    use DebugSeries::*;
    let key = match series {
        App | MainThread | DiskRead | OtherInterruptWakeups => InterfaceColorKey::SeriesApp,
        AppTerminals | TerminalThreads | PackageIdleWakeups => InterfaceColorKey::SeriesTerminals,
        ChildProcesses | DiskWritten => InterfaceColorKey::SeriesChildren,
        OtherThreads => InterfaceColorKey::TextTertiary,
    };
    theme.interface_color(key, InterfaceSection::DebugInfo)
}

/// `on_pointer` is told the slot under the pointer, `None` once it leaves.
pub(super) fn tile_chart(
    chart: TileChart,
    hovered_slot: Option<usize>,
    theme: &'static Theme,
    on_pointer: impl Fn(Option<usize>, &mut gpui::App) + 'static,
) -> impl IntoElement + gpui::Styled {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            paint_chart(&chart, bounds, theme, window);
            if let Some(slot) = hovered_slot {
                let x = slot_middle(slot, f32::from(bounds.size.width), chart.points.len());
                let line = strip(bounds, x - POINTER_WIDTH / 2.0, POINTER_WIDTH);
                let color = theme.interface_color(
                    InterfaceColorKey::TextSecondary,
                    InterfaceSection::DebugInfo,
                );
                window.paint_quad(fill(line, color));
            }
            let slot_count = chart.points.len();
            let on_pointer = Rc::new(on_pointer);
            let on_leaving = on_pointer.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    let x = f32::from(event.position.x - bounds.origin.x);
                    let slot = hitbox
                        .is_hovered(window)
                        .then(|| slot_at(x, f32::from(bounds.size.width), slot_count));
                    on_pointer(slot.flatten(), cx);
                }
            });
            window.on_mouse_event(move |_: &MouseExitEvent, _, _, cx| on_leaving(None, cx));
        },
    )
}

fn paint_chart(chart: &TileChart, bounds: Bounds<Pixels>, theme: &Theme, window: &mut Window) {
    let color = |key| theme.interface_color(key, InterfaceSection::DebugInfo);
    let slot_width = f32::from(bounds.size.width) / chart.points.len().max(1) as f32;
    let stall = color(InterfaceColorKey::Stall).opacity(STALL_OPACITY);
    for run in chart.stalled_slots.iter() {
        let width = (run.len() as f32 * slot_width).max(SHORTEST_STALL);
        window.paint_quad(fill(
            strip(bounds, run.start as f32 * slot_width, width),
            stall,
        ));
    }
    let midline = Bounds::new(
        bounds.origin + point(px(0.0), bounds.size.height / 2.0),
        size(bounds.size.width, px(HAIRLINE_THICKNESS)),
    );
    window.paint_quad(fill(midline, color(InterfaceColorKey::Border)));

    let app = color(InterfaceColorKey::SeriesApp);
    if chart.metric.draws_bars() {
        return paint_bars(&chart.points, bounds, app, window);
    }
    let series = chart.metric.series();
    for (index, band) in series.iter().enumerate() {
        let lower = index
            .checked_sub(1)
            .map_or(ChartEdge::Baseline, ChartEdge::TopOfBand);
        let color = series_color(*band, theme).opacity(BAND_OPACITY);
        paint_band(
            chart,
            (lower, ChartEdge::TopOfBand(index)),
            bounds,
            color,
            window,
        );
    }
    if series.is_empty() {
        let top = ChartEdge::TopOfBand(0);
        paint_band(
            chart,
            (ChartEdge::Baseline, top),
            bounds,
            app.opacity(AREA_OPACITY),
            window,
        );
        paint_line(chart, top, bounds, app, window);
    }
}

/// The whole height of the chart, `width` wide from `x` across it.
fn strip(bounds: Bounds<Pixels>, x: f32, width: f32) -> Bounds<Pixels> {
    Bounds::new(
        bounds.origin + point(px(x), px(0.0)),
        size(px(width), bounds.size.height),
    )
}

fn paint_bars(
    points: &[Option<ChartPoint>],
    bounds: Bounds<Pixels>,
    color: Hsla,
    window: &mut Window,
) {
    let slot_width = f32::from(bounds.size.width) / points.len().max(1) as f32;
    let width = (slot_width - BAR_GAP).max(1.0);
    let corners = Corners::all(px(BAR_CORNER_RADIUS.min(width / 2.0)));
    let chart_height = f32::from(bounds.size.height);
    for (index, point_in_slot) in points.iter().enumerate() {
        let total = point_in_slot.as_ref().map_or(0.0, ChartPoint::total) as f32;
        if total <= 0.0 {
            continue;
        }
        let height = (total * chart_height).max(1.0);
        let bar = Bounds::new(
            bounds.origin + point(px(index as f32 * slot_width), px(chart_height - height)),
            size(px(width), px(height)),
        );
        window.paint_quad(fill(bar, color).corner_radii(corners));
    }
}

/// Each run of readings along one edge, left to right.
fn edge_lines(
    chart: &TileChart,
    edge: ChartEdge,
    bounds: Bounds<Pixels>,
) -> Vec<Vec<gpui::Point<Pixels>>> {
    let slot_width = f32::from(bounds.size.width) / chart.points.len().max(1) as f32;
    let height = f32::from(bounds.size.height);
    placed_segments(&chart.points)
        .into_iter()
        .map(|segment| {
            segment
                .into_iter()
                .map(|(place, reading)| {
                    let up = reading.share_at(edge) as f32 * height;
                    bounds.origin + point(px(place as f32 * slot_width), px(height - up))
                })
                .collect()
        })
        .collect()
}

fn paint_band(
    chart: &TileChart,
    (lower, upper): (ChartEdge, ChartEdge),
    bounds: Bounds<Pixels>,
    color: Hsla,
    window: &mut Window,
) {
    let mut area = PathBuilder::fill();
    let lowers = edge_lines(chart, lower, bounds);
    for (mut outline, lower) in edge_lines(chart, upper, bounds).into_iter().zip(lowers) {
        outline.extend(lower.into_iter().rev());
        area.add_polygon(&outline, true);
    }
    if let Ok(area) = area.build() {
        window.paint_path(area, color);
    }
}

fn paint_line(
    chart: &TileChart,
    edge: ChartEdge,
    bounds: Bounds<Pixels>,
    color: Hsla,
    window: &mut Window,
) {
    let mut line = PathBuilder::stroke(px(LINE_WIDTH));
    for segment in edge_lines(chart, edge, bounds) {
        line.add_polygon(&segment, false);
    }
    if let Ok(line) = line.build() {
        window.paint_path(line, color);
    }
}
