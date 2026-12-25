//! The Actions page's rows dragged by their handles into a new order, which is
//! the play menu's and, on Export, the file's. See docs/design/actions.md.

use std::collections::HashMap;
use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, DragMoveEvent, IntoElement, Render, SharedString, Stateful, Window,
    div, prelude::*, px, svg,
};
use multishell_ui::components::row_insertion::is_in_lower_half;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::BUTTON_GLYPH_SIZE;
use multishell_ui::components::settings_style::form::{
    CONTROL_TEXT_SIZE, ROW_VERTICAL_INSET, RULE_THICKNESS,
};
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::motion::Slides;
use uuid::Uuid;

use crate::words::t;

/// Out over the row's padding and half the rule, so the gap between two rows
/// takes a drop too, and the line lies on the rule.
const DROP_REACH: f32 = ROW_VERTICAL_INSET + RULE_THICKNESS / 2.0;
const DRAGGED_ROW_OPACITY: f32 = 0.4;
const PREVIEW_SIDE_INSET: f32 = 8.0;
const PREVIEW_VERTICAL_INSET: f32 = 4.0;
const PREVIEW_RADIUS: f32 = 6.0;

/// What a row's drag carries: the row picked up.
#[derive(Clone, Copy, Debug)]
pub(super) struct DraggedAction(pub(super) Uuid);

/// The row under the pointer, and whether the dragged row goes after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ActionRowDrop {
    pub(super) row: usize,
    pub(super) is_after: bool,
}

impl ActionRowDrop {
    /// The index the moved row ends at; `None` where it would stay where it
    /// is, which draws no line.
    pub(super) fn destination(self, source: usize) -> Option<usize> {
        let gap = if self.is_after {
            self.row + 1
        } else {
            self.row
        };
        let destination = if gap > source { gap - 1 } else { gap };
        (destination != source).then_some(destination)
    }
}

/// A drag under way: the row in the air and the row it would land beside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ActionDrag {
    pub(super) dragged: Uuid,
    pub(super) drop: Option<ActionRowDrop>,
}

impl ActionDrag {
    /// The drag after the pointer moves, as `row` sees it: `half` is the
    /// half of `row` the pointer is in, `None` when it is off the row.
    pub(super) fn moved(
        previous: Option<ActionDrag>,
        dragged: Uuid,
        row: usize,
        half: Option<bool>,
    ) -> ActionDrag {
        let drop = previous
            .filter(|it| it.dragged == dragged)
            .and_then(|it| it.drop);
        let drop = match half {
            Some(is_after) => Some(ActionRowDrop { row, is_after }),
            None => drop.filter(|it| it.row != row),
        };
        ActionDrag { dragged, drop }
    }

    /// Where the dragged row of `rows` lands at the line now showing; `None`
    /// for no line: the dragged row gone, or the line in a gap beside it.
    pub(super) fn destination(&self, rows: &[Uuid]) -> Option<(ActionRowDrop, usize)> {
        let drop = self.drop?;
        let source = rows.iter().position(|it| *it == self.dragged)?;
        Some((drop, drop.destination(source)?))
    }
}

/// How tall each row was as the pointer last moved, and those still on their
/// way to the place a drop gave them.
#[derive(Default)]
pub(super) struct ActionRowSlides {
    heights: HashMap<Uuid, f32>,
    slides: Slides<Uuid>,
}

impl ActionRowSlides {
    pub(super) fn measured(&mut self, row: Uuid, event: &DragMoveEvent<DraggedAction>) {
        let height = f32::from(event.bounds.size.height);
        self.heights.insert(row, height);
    }

    pub(super) fn dropped(&mut self, before: &[Uuid], after: &[Uuid], now: Instant) {
        let height_of = |row| self.heights.get(&row).copied().unwrap_or_default();
        self.slides.shuffled(before, after, height_of, now);
    }

    /// How far below its place a row is drawn.
    pub(super) fn displacement(&self, row: Uuid, now: Instant) -> f32 {
        self.slides.displacement(row, now)
    }

    /// Whether any row is still to be drawn nearer its place than at `now`.
    pub(super) fn are_moving(&mut self, now: Instant) -> bool {
        self.slides.forget_finished(now);
        self.slides.is_moving()
    }
}

/// The drag for `row` after a pointer move reported to it.
pub(super) fn drag_after_move(
    previous: Option<ActionDrag>,
    row: usize,
    event: &DragMoveEvent<DraggedAction>,
) -> Option<ActionDrag> {
    let dragged = event.dragged_item().downcast_ref::<DraggedAction>()?;
    let bounds = event.bounds;
    let half = bounds.contains(&event.event.position).then(|| {
        is_in_lower_half(
            f32::from(event.event.position.y - bounds.top()),
            f32::from(bounds.size.height),
        )
    });
    Some(ActionDrag::moved(previous, dragged.0, row, half))
}

/// The three lines a row is dragged by.
pub(super) fn drag_handle(row: Uuid, name: &str, colors: SettingsColors) -> Stateful<Div> {
    let shown = if name.is_empty() {
        t!("actions-name")
    } else {
        name.to_owned()
    };
    let name = SharedString::from(shown);
    div()
        .id(SharedString::from(format!("action-drag-{row}")))
        .flex_none()
        .flex()
        .items_center()
        .with_tooltip(t!("actions-drag-help"))
        .child(
            svg()
                .path(Icon::ThreeLines.path())
                .size(px(BUTTON_GLYPH_SIZE))
                .text_color(colors.secondary_text),
        )
        .on_drag(DraggedAction(row), move |_, _, _, cx| {
            let name = name.clone();
            cx.new(|_| DraggedActionPreview { name, colors })
        })
}

/// The row's name following the pointer.
struct DraggedActionPreview {
    name: SharedString,
    colors: SettingsColors,
}

impl Render for DraggedActionPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(PREVIEW_SIDE_INSET))
            .py(px(PREVIEW_VERTICAL_INSET))
            .rounded(px(PREVIEW_RADIUS))
            .bg(self.colors.control)
            .text_size(px(CONTROL_TEXT_SIZE))
            .text_color(self.colors.text)
            .child(self.name.clone())
    }
}

/// A row stretched over the gaps either side of it, dimmed while in the air.
pub(super) fn drop_target(content: AnyElement, is_dragged: bool) -> Div {
    div()
        .relative()
        .my(px(-DROP_REACH))
        .py(px(DROP_REACH))
        .when(is_dragged, |row| row.opacity(DRAGGED_ROW_OPACITY))
        .child(content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_lands_in_the_gap_the_pointer_marks() {
        let drop = |row, is_after| ActionRowDrop { row, is_after };
        assert_eq!(drop(2, true).destination(0), Some(2));
        assert_eq!(drop(2, false).destination(0), Some(1));
        assert_eq!(drop(0, false).destination(2), Some(0));
        assert_eq!(drop(0, true).destination(2), Some(1));
    }

    #[test]
    fn the_gaps_either_side_of_the_moving_row_move_nothing() {
        let drop = |row, is_after| ActionRowDrop { row, is_after };
        assert_eq!(drop(1, false).destination(1), None);
        assert_eq!(drop(1, true).destination(1), None);
        assert_eq!(drop(0, true).destination(1), None);
        assert_eq!(drop(2, false).destination(1), None);
    }

    #[test]
    fn the_row_under_the_pointer_takes_the_drop_and_one_it_left_lets_it_go() {
        let dragged = Uuid::new_v4();
        let over_second = ActionDrag::moved(None, dragged, 1, Some(true));
        assert_eq!(
            over_second.drop,
            Some(ActionRowDrop {
                row: 1,
                is_after: true
            })
        );

        let seen_by_another = ActionDrag::moved(Some(over_second), dragged, 0, None);
        assert_eq!(seen_by_another, over_second);
        let left = ActionDrag::moved(Some(over_second), dragged, 1, None);
        assert_eq!(left.drop, None);
    }

    #[test]
    fn a_new_drag_starts_with_no_drop_left_from_the_last() {
        let last = ActionDrag::moved(None, Uuid::new_v4(), 1, Some(false));
        let next = ActionDrag::moved(Some(last), Uuid::new_v4(), 0, None);
        assert_eq!(next.drop, None);
    }

    #[test]
    fn the_line_beside_the_dragged_row_shows_no_destination() {
        let rows = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
        let beside = ActionDrag::moved(None, rows[0], 1, Some(false));
        assert_eq!(beside.destination(&rows), None);
        let below_last = ActionDrag::moved(None, rows[0], 2, Some(true));
        assert_eq!(below_last.destination(&rows).map(|it| it.1), Some(2));
    }

    #[test]
    fn a_dragged_row_removed_mid_drag_shows_no_destination() {
        let rows = [Uuid::new_v4(), Uuid::new_v4()];
        let gone = ActionDrag::moved(None, Uuid::new_v4(), 1, Some(true));
        assert_eq!(gone.destination(&rows), None);
    }
}
