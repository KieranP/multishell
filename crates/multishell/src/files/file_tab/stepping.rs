//! The arrows' steps from change to change in a file tab, and the box round the one last stepped
//! to. See docs/design/files/file-tabs.md.

use std::ops::Range;

use gpui::{App, Context};
use multishell_core::shared::cycle_direction::CycleDirection;

use super::super::bar_refusal::BarRefusal;
use super::super::diff::change_anchor::ChangeAnchor;
use super::super::diff::change_steps::{
    LitArrows, StepOrigin, refusal_past_the_ends, step, step_origin,
};
use super::super::diff::text_selection::TextSelection;
use super::super::file_reads::shows_split;
use super::{FileTab, Shown};

impl FileTab {
    pub(crate) fn step_change(&mut self, direction: CycleDirection, cx: &mut Context<FileTab>) {
        let found = self.shown_changes(cx);
        let Some(start) = step(found, self.step_origin(found, cx), direction) else {
            return;
        };
        self.stepped = found.iter().position(|change| change.start == start);
        self.reveal_row(start, cx);
        cx.notify();
    }

    pub(super) fn lit_arrows(&self, cx: &App) -> LitArrows {
        if self.shows_page(cx) {
            return LitArrows::default();
        }
        let found = self.shown_changes(cx);
        LitArrows::at(self.step_origin(found, cx), found)
    }

    pub(super) fn shown_changes(&self, cx: &App) -> &[Range<usize>] {
        match &self.shown {
            Shown::Text(rows) => rows.changes(shows_split(rows, cx)),
            _ => &[],
        }
    }

    fn step_origin(&self, found: &[Range<usize>], cx: &App) -> StepOrigin {
        let stepped = self
            .stepped
            .and_then(|place| found.get(place))
            .map(|change| change.start);
        // The list has yet to scroll to the last step.
        if let Some(stepped) = stepped
            && self.list.0.borrow().deferred_scroll_to_item.is_some()
        {
            return StepOrigin::At(stepped);
        }
        let selected = self
            .shown_selection(cx)
            .and_then(TextSelection::row_to_step_from);
        step_origin(stepped, selected, &self.rows_in_view(cx))
    }

    /// The rows of the change last stepped to, which the view boxes.
    pub(super) fn stepped_rows(&self, cx: &App) -> Option<Range<usize>> {
        self.shown_changes(cx).get(self.stepped?).cloned()
    }

    pub(super) fn stepped_change(&self) -> Option<ChangeAnchor> {
        let rows = self.rows()?;
        ChangeAnchor::of(&rows.unified, self.stepped?)
    }

    /// The bar draws arrows only over rows with line changes.
    pub(crate) fn refusal_to_step(
        &self,
        direction: CycleDirection,
        cx: &App,
    ) -> Option<BarRefusal> {
        if let Some(refusal) = self.refusal_to_act_on_drawn_rows(cx) {
            return Some(refusal);
        }
        if let Some(rows) = self.rows()
            && rows.counts.is_empty()
        {
            return Some(BarRefusal::NoChangeThatWay);
        }
        refusal_past_the_ends(self.lit_arrows(cx), direction)
    }
}

#[cfg(test)]
mod tests {
    use multishell_ui::appearance::set_default_appearance_for_test;

    use std::sync::Arc;

    use super::super::super::diff::diff_rows::tests::patched_rows;
    use super::super::super::diff_view::row_height;
    use super::super::super::image_copies::ImageCopies;
    use super::super::super::notice::Notice;
    use super::super::tests::{
        boxed_row, in_gutter, long_tab, scroll_list, show_rows, shown_tab, step, three_rows,
        unread_tab,
    };
    use super::*;

    #[gpui::test]
    fn a_step_is_refused_until_rows_with_a_change_that_way_are_shown(
        cx: &mut gpui::TestAppContext,
    ) {
        cx.update(set_default_appearance_for_test);
        let (view, cx) = cx.add_window_view(|_, cx| unread_tab(cx));
        let refusal = |direction, cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |view, cx| view.refusal_to_step(direction, cx))
        };

        assert_eq!(refusal(CycleDirection::Next, cx), Some(BarRefusal::NotRead));
        view.update(cx, |view, _| view.shown = Shown::Notice(Notice::binary(3)));
        assert_eq!(
            refusal(CycleDirection::Next, cx),
            Some(BarRefusal::ShowsNotice)
        );
        view.update(cx, |view, _| {
            view.shown = Shown::Image(ImageCopies::default())
        });
        assert_eq!(
            refusal(CycleDirection::Next, cx),
            Some(BarRefusal::ShowsImage)
        );
        view.update(cx, |view, _| {
            view.shown = Shown::Text(Arc::new(three_rows()));
        });
        assert_eq!(
            refusal(CycleDirection::Next, cx),
            Some(BarRefusal::NoChangeThatWay)
        );
        view.update(cx, |view, _| {
            view.shown = Shown::Text(Arc::new(patched_rows(&["+new"])));
        });
        assert_eq!(refusal(CycleDirection::Next, cx), None);
        assert_eq!(
            refusal(CycleDirection::Previous, cx),
            Some(BarRefusal::NoChangeThatWay)
        );
    }

    #[gpui::test]
    fn the_stepped_changes_box_stands_in_the_text_clear_of_the_gutter(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = long_tab(&[1, 2], cx);
        step(&view, CycleDirection::Next, cx);

        let edge = cx.debug_bounds("stepped-box 1").unwrap();
        let column = cx.debug_bounds("diff-column 0").unwrap();
        let gutter = view.read_with(cx, |view, _| {
            view.measured_columns.as_ref().unwrap().columns[0].gutter_width
        });

        assert!(edge.left() > column.left() + gpui::px(gutter));
        assert!(edge.right() < column.right());
        assert!(cx.debug_bounds("stepped-box 2").is_some());
        assert!(cx.debug_bounds("stepped-box 3").is_none());
    }

    #[gpui::test]
    fn a_step_after_a_scroll_by_hand_goes_on_from_what_is_in_view(cx: &mut gpui::TestAppContext) {
        let (view, cx) = long_tab(&[2, 100, 198], cx);
        let row = row_height(12.0);
        assert_eq!(step(&view, CycleDirection::Next, cx), Some(2));

        scroll_list(&view, -100.0 * row, cx);

        assert_eq!(step(&view, CycleDirection::Next, cx), Some(100));
        assert_eq!(step(&view, CycleDirection::Next, cx), Some(198));
        scroll_list(&view, -90.0 * row, cx);
        assert_eq!(step(&view, CycleDirection::Previous, cx), Some(2));
    }

    #[gpui::test]
    fn steps_in_a_view_too_short_for_the_rows_above_a_change_still_go_on(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = long_tab(&[50, 100, 150], cx);
        let two_rows_and_a_half = gpui::px(2.5 * row_height(12.0));
        cx.simulate_resize(gpui::size(gpui::px(600.0), two_rows_and_a_half));
        cx.run_until_parked();

        for row in [50, 100, 150] {
            assert_eq!(step(&view, CycleDirection::Next, cx), Some(row));
        }
    }

    #[gpui::test]
    fn two_steps_before_a_draw_go_two_changes_on(cx: &mut gpui::TestAppContext) {
        let (view, cx) = long_tab(&[2, 100, 198], cx);

        view.update(cx, |view, cx| {
            view.step_change(CycleDirection::Next, cx);
            view.step_change(CycleDirection::Next, cx);
        });

        assert_eq!(boxed_row(&view, cx), Some(100));
    }

    #[gpui::test]
    fn the_box_stays_on_its_change_over_a_re_read_and_a_hide(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);
        view.update(cx, |view, cx| view.set_in_front(true, cx));
        show_rows(&view, &[" a", "-b", "+B", " c", "+d"], cx);
        step(&view, CycleDirection::Next, cx);
        assert_eq!(step(&view, CycleDirection::Next, cx), Some(4));

        show_rows(&view, &["+new", " a", "-b", "+B", " c", "+d", "+e"], cx);
        assert_eq!(boxed_row(&view, cx), Some(5));

        view.update(cx, |view, cx| view.set_in_front(false, cx));
        assert_eq!(boxed_row(&view, cx), None);
        view.update(cx, |view, cx| view.set_in_front(true, cx));
        show_rows(&view, &[" a", "-b", "+B", " c", "+d"], cx);
        assert_eq!(boxed_row(&view, cx), Some(4));

        show_rows(&view, &[" a", "-b", "+B", " c"], cx);
        assert_eq!(boxed_row(&view, cx), None);
    }

    #[gpui::test]
    fn the_box_survives_a_second_hide_before_the_rows_are_back(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);
        view.update(cx, |view, cx| view.set_in_front(true, cx));
        show_rows(&view, &[" a", "+b"], cx);
        step(&view, CycleDirection::Next, cx);

        view.update(cx, |view, cx| {
            view.set_in_front(false, cx);
            view.set_in_front(true, cx);
            view.set_in_front(false, cx);
            view.set_in_front(true, cx);
        });
        show_rows(&view, &[" a", "+b"], cx);

        assert_eq!(boxed_row(&view, cx), Some(1));
    }

    #[gpui::test]
    fn a_click_off_the_box_lets_it_go_and_the_next_step_counts_from_the_click(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        show_rows(&view, &["+a", " b", "+c", " d", " e", "+f"], cx);
        assert_eq!(step(&view, CycleDirection::Next, cx), Some(0));
        let (inside, outside) = (in_gutter(&view, 0, cx), in_gutter(&view, 4, cx));

        cx.simulate_click(inside, gpui::Modifiers::none());
        assert_eq!(boxed_row(&view, cx), Some(0));
        cx.simulate_click(outside, gpui::Modifiers::none());
        assert_eq!(boxed_row(&view, cx), None);

        assert_eq!(step(&view, CycleDirection::Next, cx), Some(5));
    }
}
