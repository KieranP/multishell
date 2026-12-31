//! The arrows' steps from change to change in the All changes tab, and the box
//! round the one last stepped to. See docs/design/files/all-changes-tab.md.

use std::ops::Range;

use gpui::{Context, px};
use multishell_core::shared::cycle_direction::CycleDirection;

use super::super::bar_refusal::BarRefusal;
use super::super::diff::change_anchor::ChangeAnchor;
use super::super::diff::change_steps::{
    LitArrows, StepOrigin, change_at, refusal_past_the_ends, step, step_origin,
};
use super::held_places::ItemKey;
use super::placement::Place;
use super::{AllChangesTab, ChangedFile, Item};

impl AllChangesTab {
    pub(super) fn stepped_file(&self) -> Option<&ChangedFile> {
        let item = self.items.get(self.stepped?)?;
        self.files.get(item.file())
    }

    /// The change last stepped to where it lies in `path`'s rows, to find it
    /// again in the rows its next read brings.
    pub(super) fn stepped_change_in(&self, path: &str) -> Option<ChangeAnchor> {
        let (file, boxed) = self.stepped_box()?;
        let file = self
            .files
            .get(file)
            .filter(|file| file.change.path == path)?;
        let rows = file.content.rows()?;
        let place = rows
            .changes(self.draws_split(rows))
            .iter()
            .position(|change| change.start == boxed.start)?;
        ChangeAnchor::of(&rows.unified, place)
    }

    /// Before files lose their rows to a hide or another scope.
    pub(super) fn keep_stepped_change(&mut self) {
        let Some(path) = self.stepped_file().map(|file| file.change.path.clone()) else {
            return;
        };
        if let Some(change) = self.stepped_change_in(&path) {
            self.unread_change = Some((path, change));
        }
    }

    pub(super) fn item_of_change(&self, path: &str, change: &ChangeAnchor) -> Option<usize> {
        let file = self.files.get(self.file_of(path)?)?;
        let rows = file.content.rows()?;
        let place = change.place_in(&rows.unified)?;
        let row = rows.changes(self.draws_split(rows)).get(place)?.start;
        let (item, is_own) = self.item_of(path, &ItemKey::Row(row))?;
        is_own.then_some(item)
    }

    /// The file and rows of the change the arrows last stepped to, which the view boxes.
    pub(super) fn stepped_box(&self) -> Option<(usize, Range<usize>)> {
        let stop = change_at(&self.stops, self.stepped?)?;
        let first = self.items.get(stop.start)?;
        let last = self.items.get(stop.end.checked_sub(1)?)?;
        match (first, last) {
            (Item::Row { file, row: start }, Item::Row { row: end, .. }) => {
                Some((*file, *start..*end + 1))
            }
            _ => None,
        }
    }

    /// A step the list has not drawn since, its change not laid out, so a step
    /// from the top of the view would undo it.
    fn is_step_untaken(&self) -> bool {
        self.stepped.is_some_and(|stepped| {
            let awaited = self.awaited_place.as_ref();
            awaited.is_some_and(|awaited| awaited.item == stepped)
                && self.list.bounds_for_item(stepped).is_none()
        })
    }

    fn step_origin(&self) -> StepOrigin {
        if let Some(stepped) = self.stepped
            && self.is_step_untaken()
        {
            return StepOrigin::At(stepped);
        }
        let selected = self.shown_selection().and_then(|(file, selection)| {
            let path = self.path_of(file)?;
            let row = selection.row_to_step_from()?;
            let (item, is_own) = self.item_of(path, &ItemKey::Row(row))?;
            is_own.then_some(item)
        });
        step_origin(self.stepped, selected, &self.items_starting_in_view())
    }

    /// The items whose tops are in view.
    fn items_starting_in_view(&self) -> Range<usize> {
        let top = self.list.logical_scroll_top();
        let first = top.item_ix + usize::from(top.offset_in_item > px(0.0));
        let bottom = self.list.viewport_bounds().bottom();
        let count = (first..self.items.len())
            .map_while(|item| self.list.bounds_for_item(item))
            .take_while(|bounds| bounds.top() < bottom)
            .count();
        first..first + count
    }

    pub(super) fn lit_arrows(&self) -> LitArrows {
        LitArrows::at(self.step_origin(), &self.stops)
    }

    /// The arrows count from a stop only once it is laid out, so a step
    /// asked again before the list draws is refused rather than undone.
    pub(crate) fn refusal_to_step(&self, direction: CycleDirection) -> Option<BarRefusal> {
        if let Some(refusal) = self.refusal_to_act_on_rows() {
            return Some(refusal);
        }
        if self.is_step_untaken() {
            return Some(BarRefusal::NotYetTaken);
        }
        refusal_past_the_ends(self.lit_arrows(), direction)
    }

    pub(crate) fn step_change(
        &mut self,
        direction: CycleDirection,
        cx: &mut Context<AllChangesTab>,
    ) {
        let Some(target) = step(&self.stops, self.step_origin(), direction) else {
            return;
        };
        self.stepped = Some(target);
        self.unread_change = None;
        self.go_to_item(target, Place::UnderContextRows, cx);
        cx.notify();
    }

    pub(super) fn has_change_to_step_to(&self) -> bool {
        !self.stops.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::diff::diff_rows::tests::patched_rows;
    use super::super::super::notice::Notice;
    use super::super::Content;
    use super::super::item_geometry::at_top;
    use super::super::tests::{
        WindowPoint, added_rows, drag, in_gutter, land_by, path, since_branch, tab_of,
    };
    use super::*;

    fn stepped_box(
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) -> Option<(usize, Range<usize>)> {
        view.read_with(cx, |view, _| view.stepped_box())
    }

    fn step_down(view: &gpui::Entity<AllChangesTab>, cx: &mut gpui::VisualTestContext) {
        view.update(cx, |view, cx| view.step_change(CycleDirection::Next, cx));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_step_boxes_the_whole_change_it_lands_on(cx: &mut gpui::TestAppContext) {
        let (view, cx) = tab_of(vec![added_rows(&["a", "b"]), added_rows(&["c"])], cx);

        step_down(&view, cx);

        assert_eq!(stepped_box(&view, cx), Some((0, 0..2)));
    }

    #[gpui::test]
    fn the_box_stays_on_its_change_when_a_file_above_is_read_with_more_rows(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![added_rows(&["a"]), added_rows(&["c", "d"])], cx);
        step_down(&view, cx);
        step_down(&view, cx);

        view.update(cx, |view, cx| {
            view.land_file(&path(0), added_rows(&["a", "b", "c"]), false, cx);
        });

        assert_eq!(stepped_box(&view, cx), Some((1, 0..2)));
    }

    #[gpui::test]
    fn the_box_stays_on_its_change_when_its_own_file_is_read_again_until_it_has_gone(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![added_rows(&["a"]), added_rows(&["c"])], cx);
        step_down(&view, cx);
        let land = |content, cx: &mut gpui::VisualTestContext| {
            view.update(cx, |view, cx| view.land_file(&path(0), content, false, cx));
            cx.run_until_parked();
            stepped_box(&view, cx)
        };

        assert_eq!(land(added_rows(&["a", "b"]), cx), Some((0, 0..2)));
        assert_eq!(land(Content::Notice(Notice::binary(3)), cx), None);
    }

    #[gpui::test]
    fn the_box_stays_on_its_change_as_a_fold_opens_or_another_file_is_collapsed(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut folding = vec!["+a"];
        folding.extend([" kept"; 30]);
        let folding = Content::Rows(std::sync::Arc::new(patched_rows(&folding)));
        let (view, cx) = tab_of(vec![folding, added_rows(&["c", "d"])], cx);
        step_down(&view, cx);
        step_down(&view, cx);

        view.update(cx, |view, cx| view.open_fold(0, &(4..31), cx));
        assert_eq!(stepped_box(&view, cx), Some((1, 0..2)));
        view.update(cx, |view, cx| view.toggle_collapsed(0, cx));
        assert_eq!(stepped_box(&view, cx), Some((1, 0..2)));

        view.update(cx, |view, cx| view.toggle_collapsed(1, cx));
        assert_eq!(stepped_box(&view, cx), None);
    }

    #[gpui::test]
    fn a_click_off_the_box_lets_it_go_and_the_next_step_counts_from_the_click(
        cx: &mut gpui::TestAppContext,
    ) {
        let contents = [&["a"][..], &["b"], &["c"]].map(added_rows).to_vec();
        let (view, cx) = tab_of(contents, cx);
        step_down(&view, cx);
        let (inside, outside) = (in_gutter(&view, 0, 0, cx), in_gutter(&view, 1, 0, cx));

        cx.simulate_click(inside, gpui::Modifiers::none());
        assert_eq!(stepped_box(&view, cx), Some((0, 0..1)));
        drag(outside, in_row_end(&view, 1, 0, cx), cx);
        assert_eq!(stepped_box(&view, cx), None);

        step_down(&view, cx);
        assert_eq!(stepped_box(&view, cx), Some((2, 0..1)));
    }

    fn in_row_end(
        view: &gpui::Entity<AllChangesTab>,
        file: usize,
        row: usize,
        cx: &mut gpui::VisualTestContext,
    ) -> WindowPoint {
        in_gutter(view, file, row, cx) + gpui::point(px(300.0), px(0.0))
    }

    #[gpui::test]
    fn a_step_lands_on_a_change_at_the_top_of_the_view_after_a_scroll_by_hand(
        cx: &mut gpui::TestAppContext,
    ) {
        let contents = (0..60).map(|_| added_rows(&["a"])).collect();
        let (view, cx) = tab_of(contents, cx);
        step_down(&view, cx);
        view.update(cx, |view, cx| {
            let item_ix = view.item_of(&path(30), &ItemKey::Row(0)).unwrap().0;
            view.list.scroll_to(at_top(item_ix));
            cx.notify();
        });
        cx.run_until_parked();

        step_down(&view, cx);

        assert_eq!(stepped_box(&view, cx), Some((30, 0..1)));
    }

    #[gpui::test]
    fn two_steps_before_a_draw_go_two_changes_on(cx: &mut gpui::TestAppContext) {
        let contents = (0..60).map(|_| added_rows(&["a"])).collect();
        let (view, cx) = tab_of(contents, cx);

        view.update(cx, |view, cx| {
            let item_ix = view.item_of(&path(30), &ItemKey::Row(0)).unwrap().0;
            view.list.scroll_to(at_top(item_ix));
            view.step_change(CycleDirection::Next, cx);
            view.step_change(CycleDirection::Next, cx);
        });

        assert_eq!(stepped_box(&view, cx), Some((31, 0..1)));
    }

    #[gpui::test]
    fn the_box_comes_back_with_its_rows_after_a_hide_or_another_scope(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![added_rows(&["a"]), added_rows(&["c"])], cx);
        step_down(&view, cx);
        step_down(&view, cx);
        assert_eq!(stepped_box(&view, cx), Some((1, 0..1)));

        view.update(cx, |view, cx| {
            view.is_in_front = true;
            view.set_in_front(false, cx);
            view.set_in_front(true, cx);
            view.set_in_front(false, cx);
            view.set_in_front(true, cx);
        });
        assert_eq!(stepped_box(&view, cx), None);
        view.update(cx, |view, cx| {
            view.land_file(&path(0), added_rows(&["a"]), false, cx);
            view.land_file(&path(1), added_rows(&["c"]), false, cx);
        });
        assert_eq!(stepped_box(&view, cx), Some((1, 0..1)));

        land_by(&[path(0), path(1)], since_branch("main"), &view, cx);
        view.update(cx, |view, cx| {
            view.land_file(&path(1), added_rows(&["c"]), false, cx);
        });
        assert_eq!(stepped_box(&view, cx), Some((1, 0..1)));
    }

    #[gpui::test]
    fn the_bar_has_its_step_arrows_only_where_there_is_a_change_to_step_to(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![Content::Notice(Notice::binary(3))], cx);
        assert!(cx.debug_bounds("next-change").is_none());

        view.update(cx, |view, cx| {
            view.land_file(&path(0), added_rows(&["a"]), false, cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("next-change").is_some());

        view.update(cx, |view, cx| view.toggle_collapsed(0, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("next-change").is_none());
    }

    fn refusal_to_step(
        direction: CycleDirection,
        view: &gpui::Entity<AllChangesTab>,
        cx: &mut gpui::VisualTestContext,
    ) -> Option<BarRefusal> {
        view.read_with(cx, |view, _| view.refusal_to_step(direction))
    }

    #[gpui::test]
    fn a_step_is_refused_until_the_list_lands_and_where_the_arrow_greys_out(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = tab_of(vec![added_rows(&["a"]), added_rows(&["b"])], cx);
        assert_eq!(
            refusal_to_step(CycleDirection::Next, &view, cx),
            Some(BarRefusal::NotRead)
        );
        view.update(cx, |view, _| view.has_listed = true);

        assert_eq!(refusal_to_step(CycleDirection::Next, &view, cx), None);
        step_down(&view, cx);
        step_down(&view, cx);
        assert_eq!(
            refusal_to_step(CycleDirection::Next, &view, cx),
            Some(BarRefusal::NoChangeThatWay)
        );
        assert_eq!(refusal_to_step(CycleDirection::Previous, &view, cx), None);
    }

    #[gpui::test]
    fn a_step_asked_before_the_last_one_is_drawn_is_refused_until_it_is(
        cx: &mut gpui::TestAppContext,
    ) {
        let contents = (0..202).map(|_| added_rows(&["a"])).collect();
        let (view, cx) = tab_of(contents, cx);
        view.update(cx, |view, cx| {
            view.has_listed = true;
            view.collapsed = (1..201).map(path).collect();
            view.rebuild(cx);
        });
        step_down(&view, cx);

        let refused_before_drawing = view.update(cx, |view, cx| {
            view.step_change(CycleDirection::Next, cx);
            view.refusal_to_step(CycleDirection::Previous)
        });

        assert_eq!(refused_before_drawing, Some(BarRefusal::NotYetTaken));
        cx.run_until_parked();
        assert_eq!(refusal_to_step(CycleDirection::Previous, &view, cx), None);
    }
}
