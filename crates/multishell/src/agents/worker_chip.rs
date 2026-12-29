//! A pane's workers as a chip, a count in the colour of what they are doing,
//! listing them under the pointer. See docs/design/agents/subagents.md.

use multishell_ui::components::icon_glyph::icon_glyph;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, ElementId, FontWeight, IntoElement, Render, Role, SharedString, Task,
    Window, div, prelude::*, px,
};
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::id::PaneId;
use multishell_daemon::WorkerSummary;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::hover_popover::HoverPopover;
use multishell_ui::components::popover::PopoverColors;
use multishell_ui::components::spacer::spacer;
use multishell_ui::fonts::{MEDIUM_WEIGHT, MONOSPACED_FAMILY};
use multishell_ui::icons::Icon;
use multishell_ui::metrics::Metrics;
use multishell_ui::periodic_redraw::redraw_every;
use multishell_ui::sized_text::SizedText;
use multishell_ui::text_width::{TextFace, TextWidth, tabular_digits};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection};

use super::activity::began_for;
use super::elapsed::short_elapsed_since;
use super::workers::{
    chip_count, chip_state, nested, occurrence_text, worker_count_text, worker_name, worker_state,
};
use crate::session_state_dot::{session_state_dot, state_color};
use crate::spoken;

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
/// Inside the card's border, which adds a point to it.
const LIST_MINIMUM_WIDTH: f32 = 199.0;
/// A description runs to 200 characters, which is cut short of this.
const LIST_MAXIMUM_WIDTH: f32 = 419.0;
/// Leaves the state, the count and the time their room beside a name of 64 letters.
const NAME_MAXIMUM_WIDTH: f32 = 240.0;
const ELAPSED_COLUMN_WIDTH: f32 = 38.0;
const ELAPSED_GAP: f32 = 12.0;
/// The list's times move by the second, where a row's move by ten.
const LIST_TICK: Duration = Duration::from_secs(1);
const CHIP_SELECTOR: &str = "worker-chip";
const LIST_SELECTOR: &str = "worker-list";
const ELAPSED_SELECTOR: &str = "worker-elapsed";

/// What `worker_chip` takes of a row, for a row deciding what it can keep.
pub(crate) fn chip_width(workers: &[WorkerSummary], metrics: Metrics, width_of: TextWidth) -> f32 {
    let count = chip_count(workers).to_string();
    2.0 * CHIP_SIDE_PADDING
        + metrics.small()
        + CHIP_PART_GAP
        + width_of(
            &count,
            TextFace::InterfaceDigits(FontWeight::SEMIBOLD),
            metrics.badge(),
        )
}

/// `None` with nothing out and nothing failed, which draws no chip.
pub(crate) fn worker_chip(
    id: impl Into<ElementId>,
    pane: PaneId,
    workers: &[WorkerSummary],
    cx: &App,
) -> Option<AnyElement> {
    if workers.is_empty() {
        return None;
    }
    let appearance = cx.global::<Appearance>();
    let (theme, metrics) = (appearance.theme, appearance.metrics);
    let color = state_color(chip_state(workers), theme);
    let listed: Rc<[WorkerSummary]> = workers.into();
    let said = listed.clone();
    let id = id.into();
    let chip = div()
        .id(id.clone())
        .debug_selector(|| CHIP_SELECTOR.to_owned())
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
        .sized_text(metrics.badge())
        .font_weight(FontWeight::SEMIBOLD)
        .child(icon_glyph(Icon::Branch, metrics.small(), color))
        .child(
            div()
                .font_features(tabular_digits())
                .child(SharedString::from(chip_count(workers).to_string())),
        );
    let list = move |window: &mut Window, cx: &mut App| {
        let key = SharedString::from(format!("worker-list-{pane}"));
        let list = window.use_keyed_state(key, cx, |_, cx| WorkerList::new(pane, cx));
        list.update(cx, |list, _| list.workers = listed);
        list.into_any_element()
    };
    let color_of = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    let colors = PopoverColors {
        background: color_of(InterfaceColorKey::Background),
        border: color_of(InterfaceColorKey::Border),
        text: color_of(InterfaceColorKey::Text),
    };
    let list = HoverPopover::new(id, chip, list, colors);
    Some(list.into_any_element())
}

/// Under the chip: each worker's name and description under its parent, and
/// its time out.
struct WorkerList {
    pane: PaneId,
    /// Given afresh with each draw of the chip.
    workers: Rc<[WorkerSummary]>,
    _clock: Task<()>,
}

impl WorkerList {
    fn new(pane: PaneId, cx: &mut Context<WorkerList>) -> WorkerList {
        WorkerList {
            pane,
            workers: Rc::default(),
            _clock: redraw_every(LIST_TICK, cx),
        }
    }
}

impl Render for WorkerList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<WorkerList>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
        let dot = theme.inline_state_dot_diameter();
        let now = ContinuousInstant::now();
        let working = theme.interface_color(InterfaceColorKey::Working, InterfaceSection::States);
        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(LIST_HEADER_GAP))
            .pb(px(LIST_HEADER_BOTTOM_PADDING))
            .child(icon_glyph(Icon::Branch, metrics.small(), working))
            .child(
                div()
                    .sized_text(metrics.badge())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(InterfaceColorKey::Text))
                    .child(SharedString::from(worker_count_text(&self.workers))),
            );
        let rows = (0_usize..)
            .zip(nested(&self.workers))
            .map(|(index, placed)| {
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
                            .id(("worker-state", index))
                            .pl(px(placed.depth as f32 * (dot + LIST_ROW_GAP)))
                            .child(session_state_dot(state, dot, theme)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .max_w(px(NAME_MAXIMUM_WIDTH))
                            .truncate()
                            .sized_text(metrics.badge())
                            .font_weight(MEDIUM_WEIGHT)
                            .text_color(color(InterfaceColorKey::Text))
                            .child(SharedString::from(worker_name(worker))),
                    )
                    .when_some(worker.description.clone(), |row, description| {
                        row.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .sized_text(metrics.badge())
                                .text_color(color(InterfaceColorKey::TextSecondary))
                                .child(SharedString::from(description)),
                        )
                    })
                    .when_some(occurrence_text(worker), |row, occurrences| {
                        row.child(
                            div()
                                .flex_none()
                                .sized_text(metrics.small())
                                .font_weight(MEDIUM_WEIGHT)
                                .font_features(tabular_digits())
                                .text_color(color(InterfaceColorKey::TextSecondary))
                                .child(SharedString::from(occurrences)),
                        )
                    })
                    .child(spacer(ELAPSED_GAP))
                    .child(
                        div()
                            .debug_selector(|| ELAPSED_SELECTOR.to_owned())
                            .flex_none()
                            .min_w(px(ELAPSED_COLUMN_WIDTH))
                            .flex()
                            .justify_end()
                            .font_family(MONOSPACED_FAMILY)
                            .sized_text(metrics.small())
                            .text_color(color(InterfaceColorKey::TextTertiary))
                            .child(SharedString::from(elapsed.unwrap_or_default())),
                    )
            });
        div()
            .debug_selector(|| LIST_SELECTOR.to_owned())
            .flex()
            .flex_col()
            .gap(px(LIST_LINE_GAP))
            .px(px(LIST_SIDE_PADDING))
            .py(px(LIST_END_PADDING))
            .min_w(px(LIST_MINIMUM_WIDTH))
            .max_w(px(LIST_MAXIMUM_WIDTH))
            .font_weight(FontWeight::NORMAL)
            .font_family(appearance.ui_font_family.clone())
            .child(header)
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Bounds, Modifiers, Pixels, Point, TestAppContext, VisualTestContext, point};
    use multishell_ui::appearance::set_default_appearance_for_test;

    use super::*;
    use crate::agents::workers::sample_worker;

    const JUST_UNDER_THE_WAIT: Duration = Duration::from_millis(240);
    const REST_OF_THE_WAIT: Duration = Duration::from_millis(20);

    struct OneChip {
        workers: Vec<WorkerSummary>,
    }

    impl Render for OneChip {
        fn render(&mut self, _: &mut Window, cx: &mut Context<OneChip>) -> impl IntoElement {
            let chip = worker_chip("chip", PaneId::new(), &self.workers, cx);
            div()
                .size_full()
                .child(div().flex().p(px(200.0)).children(chip))
        }
    }

    fn one_chip(cx: &mut TestAppContext) -> (gpui::Entity<OneChip>, &mut VisualTestContext) {
        cx.update(|cx| {
            set_default_appearance_for_test(cx);
        });
        cx.add_window_view(|_, _| OneChip {
            workers: vec![sample_worker("one")],
        })
    }

    fn move_to(at: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_mouse_move(at, None, Modifiers::none());
        cx.run_until_parked();
    }

    fn wait(time: Duration, cx: &mut VisualTestContext) {
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    }

    fn chip(cx: &mut VisualTestContext) -> Bounds<Pixels> {
        cx.debug_bounds(CHIP_SELECTOR).unwrap()
    }

    fn list(cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
        cx.debug_bounds(LIST_SELECTOR)
    }

    #[gpui::test]
    fn the_list_is_under_the_chip_at_once_and_goes_a_quarter_second_after_the_pointer(
        cx: &mut TestAppContext,
    ) {
        let (_, cx) = one_chip(cx);
        let chip = chip(cx);
        move_to(chip.center(), cx);
        let shown = list(cx).unwrap();
        assert_eq!(shown.center().x.round(), chip.center().x.round());
        assert!(shown.top() > chip.bottom());

        move_to(point(px(600.0), px(400.0)), cx);
        wait(JUST_UNDER_THE_WAIT, cx);
        assert!(list(cx).is_some());
        wait(REST_OF_THE_WAIT, cx);
        assert_eq!(list(cx), None);
    }

    #[gpui::test]
    fn the_list_stays_while_the_pointer_crosses_to_it_and_is_on_it(cx: &mut TestAppContext) {
        let (_, cx) = one_chip(cx);
        move_to(chip(cx).center(), cx);
        let shown = list(cx).unwrap();
        move_to(point(shown.left() + px(4.0), shown.top() - px(2.0)), cx);
        wait(JUST_UNDER_THE_WAIT, cx);
        move_to(shown.center(), cx);
        wait(Duration::from_secs(5), cx);
        assert!(list(cx).is_some());

        move_to(chip(cx).center(), cx);
        wait(Duration::from_secs(5), cx);
        assert!(list(cx).is_some());
    }

    #[gpui::test]
    fn a_worker_out_since_is_listed_while_the_list_is_up(cx: &mut TestAppContext) {
        let (view, cx) = one_chip(cx);
        move_to(chip(cx).center(), cx);
        let with_one = list(cx).unwrap().size.height;
        view.update(cx, |view, cx| {
            view.workers.push(sample_worker("two"));
            cx.notify();
        });
        cx.run_until_parked();
        assert!(list(cx).unwrap().size.height > with_one);
    }

    #[gpui::test]
    fn a_long_name_is_cut_short_and_leaves_the_time_out_inside_the_list(cx: &mut TestAppContext) {
        let (view, cx) = one_chip(cx);
        view.update(cx, |view, _| {
            view.workers = vec![WorkerSummary {
                name: Some("W".repeat(64)),
                description: Some("Reads every file".to_owned()),
                ..sample_worker("one")
            }];
        });
        move_to(chip(cx).center(), cx);

        let elapsed = cx.debug_bounds(ELAPSED_SELECTOR).unwrap();
        let inside = list(cx).unwrap().right() - px(LIST_SIDE_PADDING);
        assert!(elapsed.right() <= inside, "{elapsed:?} past {inside:?}");
    }

    #[gpui::test]
    fn a_press_elsewhere_takes_the_list_down_until_the_pointer_comes_back(cx: &mut TestAppContext) {
        let (_, cx) = one_chip(cx);
        let chip = chip(cx);
        move_to(chip.center(), cx);
        cx.simulate_click(chip.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(list(cx), None);

        move_to(point(px(600.0), px(400.0)), cx);
        move_to(chip.center(), cx);
        assert!(list(cx).is_some());
    }
}
