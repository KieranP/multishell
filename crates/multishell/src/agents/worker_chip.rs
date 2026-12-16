//! A pane's workers as a chip, a count in the colour of what they are doing,
//! listing them under the pointer. See Docs/design/agents/subagents.md.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, ElementId, FontWeight, IntoElement, Render, Role, SharedString, Task,
    Window, div, prelude::*, px, svg,
};
use multishell_core::shared::id::SessionId;
use multishell_daemon::WorkerSummary;

use super::activity::began_for;
use super::clock::redraw_every;
use super::elapsed::short_elapsed_since;
use super::workers::{
    chip_count, chip_state, nested, occurrence_text, worker_count_text, worker_name, worker_state,
};
use crate::appearance::Appearance;
use crate::components::state_dot::state_dot;
use crate::icons::Icon;
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, HAIRLINE_THICKNESS, INLINE_STATE_DOT_DIAMETER, Metrics,
};
use crate::spoken;
use crate::tabs::{dot_color_key, dot_kind};
use crate::terminal::MONOSPACED_FAMILY;
use crate::text_width::{TextFace, TextWidth};
use crate::theme::{InterfaceColorKey, InterfaceSection};

const CHIP_WASH_OPACITY: f32 = 0.14;
const CHIP_HOVERED_WASH_OPACITY: f32 = 0.26;
const CHIP_PART_GAP: f32 = 3.0;
const CHIP_SIDE_PADDING: f32 = 5.0;
const CHIP_END_PADDING: f32 = 1.0;
const LIST_ROW_GAP: f32 = 7.0;
const LIST_LINE_GAP: f32 = 4.0;
const LIST_HEADER_GAP: f32 = 5.0;
const LIST_HEADER_BOTTOM_PADDING: f32 = 2.0;
const LIST_SIDE_PADDING: f32 = 12.0;
const LIST_END_PADDING: f32 = 9.0;
const LIST_MINIMUM_WIDTH: f32 = 200.0;
/// A description runs to 200 characters, which is cut short of this.
const LIST_MAXIMUM_WIDTH: f32 = 420.0;
const ELAPSED_COLUMN_WIDTH: f32 = 38.0;
const ELAPSED_GAP: f32 = 12.0;
/// The list's times move by the second, where a row's move by ten.
const LIST_TICK: Duration = Duration::from_secs(1);

/// What `worker_chip` takes of a row, for a row deciding what it can keep.
pub(crate) fn chip_width(workers: &[WorkerSummary], metrics: Metrics, width_of: TextWidth) -> f32 {
    let count = chip_count(workers).to_string();
    2.0 * CHIP_SIDE_PADDING
        + metrics.small()
        + CHIP_PART_GAP
        + width_of(
            &count,
            TextFace::Interface(FontWeight::SEMIBOLD),
            metrics.badge(),
        )
}

/// `None` with nothing out and nothing failed, which draws no chip.
pub(crate) fn worker_chip(
    id: impl Into<ElementId>,
    pane: SessionId,
    workers: &[WorkerSummary],
    cx: &App,
) -> Option<AnyElement> {
    if workers.is_empty() {
        return None;
    }
    let appearance = cx.global::<Appearance>();
    let (theme, metrics) = (appearance.theme, appearance.metrics);
    let color = theme.interface_color(dot_color_key(chip_state(workers)), InterfaceSection::States);
    let listed: Rc<[WorkerSummary]> = workers.into();
    let said = listed.clone();
    Some(
        div()
            .id(id)
            .role(Role::Label)
            // Built only while a screen reader is on, as a row draws on every tick.
            .a11y_synthetic_children(move |node| {
                node.parent_node().set_value(spoken::workers(&said));
            })
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(CHIP_PART_GAP))
            .px(px(CHIP_SIDE_PADDING))
            .py(px(CHIP_END_PADDING))
            .rounded_full()
            .bg(color.opacity(CHIP_WASH_OPACITY))
            .hover(|chip| chip.bg(color.opacity(CHIP_HOVERED_WASH_OPACITY)))
            .text_color(color)
            .text_size(px(metrics.badge()))
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                svg()
                    .path(Icon::Branch.path())
                    .flex_none()
                    .size(px(metrics.small()))
                    .text_color(color),
            )
            .child(SharedString::from(chip_count(workers).to_string()))
            .hoverable_tooltip(move |_, cx| {
                let workers = listed.to_vec();
                cx.new(|cx| WorkerList::new(pane, workers, cx)).into()
            })
            .into_any_element(),
    )
}

/// Under the chip: each worker's name and description under its parent, and
/// its time out.
struct WorkerList {
    pane: SessionId,
    workers: Vec<WorkerSummary>,
    _clock: Task<()>,
}

impl WorkerList {
    fn new(
        pane: SessionId,
        workers: Vec<WorkerSummary>,
        cx: &mut Context<WorkerList>,
    ) -> WorkerList {
        let clock = redraw_every(LIST_TICK, cx);
        WorkerList {
            pane,
            workers,
            _clock: clock,
        }
    }
}

impl Render for WorkerList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<WorkerList>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
        let dot = INLINE_STATE_DOT_DIAMETER * theme.state_dot_scale();
        let now = Instant::now();
        let working = theme.interface_color(InterfaceColorKey::Working, InterfaceSection::States);
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(LIST_HEADER_GAP))
            .pb(px(LIST_HEADER_BOTTOM_PADDING))
            .child(
                svg()
                    .path(Icon::Branch.path())
                    .flex_none()
                    .size(px(metrics.small()))
                    .text_color(working),
            )
            .child(
                div()
                    .text_size(px(metrics.badge()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(InterfaceColorKey::Text))
                    .child(SharedString::from(worker_count_text(&self.workers))),
            );
        let rows = nested(&self.workers).into_iter().map(|placed| {
            let worker = placed.worker;
            let state = worker_state(worker);
            let elapsed = short_elapsed_since(began_for(self.pane, worker.age, cx), now);
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(LIST_ROW_GAP))
                .child(
                    div()
                        .pl(px(placed.depth as f32 * (dot + LIST_ROW_GAP)))
                        .child(state_dot(
                            dot_kind(state),
                            theme.interface_color(dot_color_key(state), InterfaceSection::States),
                            dot,
                        )),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(metrics.badge()))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(InterfaceColorKey::Text))
                        .child(SharedString::from(worker_name(worker))),
                )
                .when_some(worker.description.clone(), |row, description| {
                    row.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(metrics.badge()))
                            .text_color(color(InterfaceColorKey::TextSecondary))
                            .child(SharedString::from(description)),
                    )
                })
                .when_some(occurrence_text(worker), |row, occurrences| {
                    row.child(
                        div()
                            .flex_none()
                            .text_size(px(metrics.small()))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(color(InterfaceColorKey::TextSecondary))
                            .child(SharedString::from(occurrences)),
                    )
                })
                .child(div().flex_1().min_w(px(ELAPSED_GAP)))
                .child(
                    div()
                        .flex_none()
                        .min_w(px(ELAPSED_COLUMN_WIDTH))
                        .flex()
                        .justify_end()
                        .font_family(MONOSPACED_FAMILY)
                        .text_size(px(metrics.small()))
                        .text_color(color(InterfaceColorKey::TextTertiary))
                        .child(SharedString::from(elapsed.unwrap_or_default())),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(LIST_LINE_GAP))
            .px(px(LIST_SIDE_PADDING))
            .py(px(LIST_END_PADDING))
            .min_w(px(LIST_MINIMUM_WIDTH))
            .max_w(px(LIST_MAXIMUM_WIDTH))
            .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
            .border(px(HAIRLINE_THICKNESS))
            .border_color(color(InterfaceColorKey::Border))
            .bg(color(InterfaceColorKey::Background))
            .font_family(appearance.ui_font_family.clone())
            .child(header)
            .children(rows)
    }
}
