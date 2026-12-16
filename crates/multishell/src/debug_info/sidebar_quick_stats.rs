//! The quick stats under the sidebar's footer while the tools are on: three
//! cells that are one button, opening Debug Info.

use gpui::{
    Bounds, Context, Div, FontWeight, Hsla, IntoElement, PathBuilder, Pixels, Render, Role, Styled,
    Subscription, Window, canvas, div, point, prelude::*, px,
};

use super::chart::series_color;
use super::metric::DebugSeries;
use super::quick_stats::{QuickStats, SAMPLE_COUNT, Trend};
use super::show_debug_info;
use crate::appearance::Appearance;
use crate::components::tooltip::WithTooltip;
use crate::debug_tools::{SampleLanded, newest_samples};
use crate::detail_cover::{DetailCover, shown_cover};
use crate::metrics::{GLYPH_BUTTON_CORNER_RADIUS, text_line_height};
use crate::spoken;
use crate::text_width::tabular_digits;
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::words::t;

const OUTER_INSET: f32 = 6.0;
const SIDE_PADDING: f32 = 6.0;
const VERTICAL_PADDING: f32 = 5.0;
const CELL_GAP: f32 = 6.0;
const CELL_LINE_GAP: f32 = 1.0;
const TREND_HEIGHT: f32 = 14.0;
const TREND_LINE_WIDTH: f32 = 1.2;

/// A view of its own beside the sidebar, not in it: GPUI draws a view again with
/// anything inside it. See Docs/design/debug-tools.md.
pub(crate) struct SidebarQuickStats {
    #[cfg(test)]
    pub(crate) draw_count: usize,
    _samples: Subscription,
}

impl SidebarQuickStats {
    pub(crate) fn new(cx: &mut Context<SidebarQuickStats>) -> SidebarQuickStats {
        SidebarQuickStats {
            #[cfg(test)]
            draw_count: 0,
            _samples: cx.observe_global::<SampleLanded>(|_, cx| cx.notify()),
        }
    }
}

impl Render for SidebarQuickStats {
    fn render(&mut self, _: &mut Window, cx: &mut Context<SidebarQuickStats>) -> impl IntoElement {
        #[cfg(test)]
        {
            self.draw_count += 1;
        }
        let stats = QuickStats::of(newest_samples(SAMPLE_COUNT, cx));
        let is_selected = shown_cover(cx) == Some(DetailCover::DebugInfo);
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
        let cell = |title: String, value: String, trend: Trend, series: DebugSeries| {
            let line = |size: f32| {
                div()
                    .truncate()
                    .text_size(px(size))
                    .line_height(px(text_line_height(size)))
                    .font_weight(FontWeight::SEMIBOLD)
            };
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(CELL_LINE_GAP))
                .child(
                    line(metrics.small())
                        .text_color(color(InterfaceColorKey::TextTertiary))
                        .child(title),
                )
                .child(
                    line(metrics.badge())
                        .font_features(tabular_digits())
                        .text_color(color(InterfaceColorKey::Text))
                        .child(value),
                )
                .child(trend_line(trend, series_color(series, theme)))
        };
        let cells: [Div; 3] = [
            cell(
                t!("debug-quick-cpu"),
                stats.cpu_text(),
                stats.cpu_trend.clone(),
                DebugSeries::App,
            ),
            cell(
                t!("debug-quick-memory"),
                stats.memory_text(),
                stats.memory_trend.clone(),
                DebugSeries::ChildProcesses,
            ),
            cell(
                t!("debug-quick-disk"),
                stats.disk_text(),
                stats.disk_trend.clone(),
                DebugSeries::AppTerminals,
            ),
        ];
        div().px(px(OUTER_INSET)).pb(px(OUTER_INSET)).child(
            div()
                .id("quick-stats")
                .debug_selector(|| "quick-stats".to_owned())
                .role(Role::Button)
                .aria_label(spoken::selectable(&stats.spoken(), is_selected))
                .aria_selected(is_selected)
                .with_tooltip(t!("debug-quick-help"))
                .flex()
                .flex_row()
                .gap(px(CELL_GAP))
                .px(px(SIDE_PADDING))
                .py(px(VERTICAL_PADDING))
                .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
                .when(is_selected, |button| {
                    button.bg(color(InterfaceColorKey::SelectionBackground))
                })
                .on_click(|_, _, cx| show_debug_info(cx))
                .children(cells),
        )
    }
}

fn trend_line(trend: Trend, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let mut line = PathBuilder::stroke(px(TREND_LINE_WIDTH));
            for run in trend_runs(&trend, bounds) {
                line.add_polygon(&run, false);
            }
            if let Ok(line) = line.build() {
                window.paint_path(line, color);
            }
        },
    )
    .w_full()
    .h(px(TREND_HEIGHT))
}

/// The readings across the whole width, however few, broken where one is missing.
fn trend_runs(trend: &Trend, bounds: Bounds<Pixels>) -> Vec<Vec<gpui::Point<Pixels>>> {
    let step = bounds.size.width / trend.len().saturating_sub(1).max(1) as f32;
    let placed: Vec<_> = trend.iter().enumerate().collect();
    placed
        .split(|(_, share)| share.is_none())
        .filter(|run| run.len() > 1)
        .map(|run| {
            run.iter()
                .map(|(index, share)| {
                    let up = bounds.size.height * share.unwrap_or_default() as f32;
                    point(bounds.left() + step * *index as f32, bounds.bottom() - up)
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    fn places(trend: &[Option<f64>]) -> Vec<Vec<(f32, f32)>> {
        let bounds = Bounds::new(point(px(10.0), px(0.0)), size(px(60.0), px(14.0)));
        trend_runs(&trend.to_vec(), bounds)
            .into_iter()
            .map(|run| {
                let place = |it: gpui::Point<Pixels>| (f32::from(it.x), f32::from(it.y));
                run.into_iter().map(place).collect()
            })
            .collect()
    }

    #[test]
    fn a_trend_spans_the_width_however_few_its_readings_with_one_at_the_top_up() {
        assert_eq!(
            places(&[Some(0.0), Some(0.5), Some(1.0)]),
            [[(10.0, 14.0), (40.0, 7.0), (70.0, 0.0)]]
        );
        assert!(places(&[Some(0.5)]).is_empty());
        assert!(places(&[]).is_empty());
    }

    #[test]
    fn a_missing_reading_breaks_the_line() {
        let trend = [Some(0.0), Some(0.0), None, Some(1.0), Some(1.0)];
        assert_eq!(
            places(&trend),
            [[(10.0, 14.0), (25.0, 14.0)], [(55.0, 0.0), (70.0, 0.0)]]
        );
    }
}
