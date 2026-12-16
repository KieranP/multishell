//! One figure as a tile: its name, legend and value beside or over its chart.

use gpui::{Div, FontWeight, Hsla, IntoElement, Role, SharedString, div, prelude::*, px};

use super::chart::{TileChart, series_color, tile_chart};
use super::metric::{DebugMetric, DebugSeries, ValueTone};
use super::timeline::DebugTimeline;
use crate::metrics::{COLUMN_CORNER_RADIUS, Metrics, text_line_height};
use crate::text_width::tabular_digits;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

const TILE_PADDING: f32 = 12.0;
/// Between tiles, and between a tile's label and its chart.
pub(super) const TILE_GAP: f32 = 10.0;
const LABEL_LINE_GAP: f32 = 1.0;
const LEGEND_ENTRY_GAP: f32 = 8.0;
const AXIS_GAP: f32 = 2.0;

/// How the tiles fill a width: two to a row where both fit with their charts
/// beside their labels, else one, its chart under its label where even that cannot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TileGridLayout {
    pub(super) column_count: usize,
    shows_charts_beside_labels: bool,
}

impl TileGridLayout {
    pub(super) fn for_width(width: f32, metrics: Metrics) -> TileGridLayout {
        let narrowest_beside = TILE_PADDING * 2.0
            + metrics.debug_tile_label_width()
            + TILE_GAP
            + metrics.debug_tile_minimum_chart_width();
        let fits_two = width >= narrowest_beside * 2.0 + TILE_GAP;
        TileGridLayout {
            column_count: if fits_two { 2 } else { 1 },
            shows_charts_beside_labels: fits_two || width >= narrowest_beside,
        }
    }
}

/// What every tile is drawn with.
#[derive(Clone, Copy)]
pub(super) struct TileLook<'a> {
    pub(super) layout: TileGridLayout,
    pub(super) timeline: &'a DebugTimeline,
    /// The slot the pointer is over in any of them.
    pub(super) hovered_slot: Option<usize>,
    /// When that slot began.
    pub(super) hovered_time: Option<&'a str>,
    pub(super) theme: &'static Theme,
    pub(super) metrics: Metrics,
}

impl TileLook<'_> {
    fn color(&self, key: InterfaceColorKey) -> Hsla {
        self.theme.interface_color(key, InterfaceSection::DebugInfo)
    }
}

pub(super) fn debug_tile(
    chart: TileChart,
    look: TileLook<'_>,
    on_pointer: impl Fn(Option<usize>, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let metric = chart.metric;
    let drawn_chart = tile_chart(chart, look.hovered_slot, look.theme, on_pointer)
        .w_full()
        .h(px(look.metrics.debug_tile_chart_height()));
    let chart_column = div()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(AXIS_GAP))
        .child(
            div()
                .debug_selector(move || format!("debug-chart {metric:?}"))
                .child(drawn_chart),
        )
        .child(axis(look));
    let label = label(metric, look);
    div()
        .id(SharedString::from(format!("{metric:?}")))
        .debug_selector(move || format!("debug-tile {metric:?}"))
        .role(Role::Label)
        .aria_label(metric.title())
        .aria_value(spoken_figures(metric, look))
        .flex_1()
        .min_w_0()
        .flex()
        .gap(px(TILE_GAP))
        .p(px(TILE_PADDING))
        .rounded(px(COLUMN_CORNER_RADIUS))
        .bg(look.color(InterfaceColorKey::BlockBackground))
        .font_features(tabular_digits())
        .map(|tile| match look.layout.shows_charts_beside_labels {
            true => tile
                .flex_row()
                .items_start()
                .child(
                    label
                        .flex_none()
                        .w(px(look.metrics.debug_tile_label_width())),
                )
                .child(chart_column.flex_1()),
            false => tile.flex_col().child(label).child(chart_column),
        })
}

fn spoken_figures(metric: DebugMetric, look: TileLook<'_>) -> String {
    let slot = look.timeline.shown_slot(look.hovered_slot);
    std::iter::once(metric.value_text(slot))
        .chain(slot.and_then(|slot| metric.detail_text(slot)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn label(metric: DebugMetric, look: TileLook<'_>) -> Div {
    let slot = look.timeline.shown_slot(look.hovered_slot);
    let value_color = slot.map_or(ValueTone::Plain, |slot| metric.value_tone(slot));
    let value_color = look.color(match value_color {
        ValueTone::Plain => InterfaceColorKey::Text,
        ValueTone::Caution => InterfaceColorKey::Hitch,
        ValueTone::Alarm => InterfaceColorKey::Stall,
    });
    let metrics = look.metrics;
    div()
        .flex()
        .flex_col()
        .gap(px(LABEL_LINE_GAP))
        .child(
            div()
                .truncate()
                .text_size(px(metrics.caption()))
                .line_height(px(text_line_height(metrics.caption())))
                .text_color(look.color(InterfaceColorKey::TextSecondary))
                .child(metric.title()),
        )
        .when(!metric.series().is_empty(), |label| {
            label.child(legend(metric.series(), look))
        })
        .child(
            div()
                .truncate()
                .text_size(px(metrics.debug_tile_value_size()))
                .line_height(px(text_line_height(metrics.debug_tile_value_size())))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(value_color)
                .child(metric.value_text(slot)),
        )
        .children(
            slot.and_then(|slot| metric.detail_text(slot))
                .map(|detail| {
                    div()
                        .text_size(px(metrics.small()))
                        .line_height(px(text_line_height(metrics.small())))
                        .text_color(look.color(InterfaceColorKey::TextTertiary))
                        .child(detail)
                }),
        )
}

/// Wraps between entries alone, a colour never parted from its name.
fn legend(series: &[DebugSeries], look: TileLook<'_>) -> Div {
    let entries = series.iter().map(|band| {
        div()
            .flex()
            .flex_row()
            .whitespace_nowrap()
            .child(
                div()
                    .text_color(series_color(*band, look.theme))
                    .child("\u{25A0}\u{00A0}"),
            )
            .child(band.title())
    });
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap_x(px(LEGEND_ENTRY_GAP))
        .text_size(px(look.metrics.small()))
        .line_height(px(text_line_height(look.metrics.small())))
        .text_color(look.color(InterfaceColorKey::TextSecondary))
        .children(entries)
}

fn axis(look: TileLook<'_>) -> Div {
    let time = look.hovered_time.map(|time| {
        div()
            .text_color(look.color(InterfaceColorKey::TextSecondary))
            .child(SharedString::from(time.to_owned()))
    });
    div()
        .flex()
        .flex_row()
        .justify_between()
        .whitespace_nowrap()
        .text_size(px(look.metrics.small()))
        .line_height(px(text_line_height(look.metrics.small())))
        .text_color(look.color(InterfaceColorKey::TextTertiary))
        .child(look.timeline.range.ago_title())
        .children(time)
        .child(t!("debug-axis-now"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::DEFAULT_UI_FONT_SIZE;

    #[test]
    fn two_tiles_share_a_row_and_a_chart_sits_beside_its_label_only_where_they_fit() {
        let metrics = Metrics::new(DEFAULT_UI_FONT_SIZE);
        let layout = |width| {
            let layout = TileGridLayout::for_width(width, metrics);
            (layout.column_count, layout.shows_charts_beside_labels)
        };
        let beside = 24.0 + 234.0 + 10.0 + 130.0;
        assert_eq!(layout(beside * 2.0 + 10.0), (2, true));
        assert_eq!(layout(beside * 2.0 + 9.0), (1, true));
        assert_eq!(layout(beside), (1, true));
        assert_eq!(layout(beside - 1.0), (1, false));
    }
}
