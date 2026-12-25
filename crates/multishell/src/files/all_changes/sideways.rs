//! Each file's text scrolled sideways on its own in the All changes tab. See
//! docs/design/files/all-changes-tab.md.

use gpui::{Context, ScrollEvent, Window};

use super::AllChangesTab;

impl AllChangesTab {
    /// How far `file`'s text scrolls sideways in a box `box_width` wide.
    pub(super) fn sideways_limit(&self, file: usize, box_width: f32) -> f32 {
        self.files
            .get(file)
            .and_then(|file| self.column_cache.get(&file.change.path))
            .map_or(0.0, |measured| measured.furthest_offset_x(box_width))
    }

    /// `file`'s text scrolled sideways, held within its text where Unified
    /// narrowed it since.
    pub(in crate::files) fn offset_x(&self, file: usize, box_width: f32) -> f32 {
        let offset = self
            .files
            .get(file)
            .and_then(|file| self.offsets_x.get(&file.change.path))
            .copied()
            .unwrap_or(0.0);
        offset.min(self.sideways_limit(file, box_width))
    }

    /// A wheel event over `file`, true where its gesture moves sideways: the
    /// file's text moves, and the list must not.
    pub(in crate::files) fn wheel(
        &mut self,
        file: usize,
        event: &ScrollEvent,
        box_width: f32,
        row_height: f32,
        cx: &mut Context<AllChangesTab>,
    ) -> bool {
        let now = cx.background_executor().now();
        let Some(sideways) = self.wheel_axis.sideways_movement(event, row_height, now) else {
            self.note_scrolled();
            return false;
        };
        if self.scroll_sideways_by(-sideways, file, box_width) {
            cx.notify();
        }
        true
    }

    /// `file`'s text, right for a positive distance, stopping at either end;
    /// whether it moved.
    pub(super) fn scroll_sideways_by(
        &mut self,
        distance: f32,
        file: usize,
        box_width: f32,
    ) -> bool {
        let Some(path) = self.files.get(file).map(|file| file.change.path.clone()) else {
            return false;
        };
        let was = self.offset_x(file, box_width);
        let offset = (was + distance).clamp(0.0, self.sideways_limit(file, box_width));
        if offset != was {
            self.offsets_x.insert(path, offset);
        }
        offset != was
    }

    /// Once the file's columns are measured, its text moved only as far as
    /// shows what was asked for.
    pub(in crate::files) fn show_text_sideways(&mut self, box_width: f32, window: &Window) {
        let Some((path, text)) = self.text_to_show.take() else {
            return;
        };
        let (Some(file), Some(measured)) = (self.file_of(&path), self.column_cache.get(&path))
        else {
            return;
        };
        let was = self.offset_x(file, box_width);
        let offset = measured.offset_x_showing(&text, was, box_width, window);
        self.scroll_sideways_by(offset - was, file, box_width);
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::super::tests::{path, swipe_rows, wide_tab};

    #[gpui::test]
    fn a_sideways_swipe_moves_only_that_files_text_and_not_the_list(cx: &mut gpui::TestAppContext) {
        let (view, cx) = wide_tab(cx);

        swipe_rows(&[(-40.0, -3.0), (-2.0, -9.0)], cx);

        view.read_with(cx, |view, _| {
            assert!(
                view.offsets_x
                    .get(&path(0))
                    .is_some_and(|offset| *offset > 0.0)
            );
            assert_eq!(view.offsets_x.get(&path(1)), None);
            assert_eq!(view.list.logical_scroll_top().item_ix, 0);
            assert_eq!(view.list.logical_scroll_top().offset_in_item, px(0.0));
        });
    }

    #[gpui::test]
    fn a_vertical_swipe_leaning_sideways_for_a_moment_moves_the_list_and_not_the_text(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = wide_tab(cx);

        swipe_rows(&[(-3.0, -40.0), (-9.0, -2.0)], cx);

        view.read_with(cx, |view, _| {
            assert_eq!(view.offsets_x.get(&path(0)), None);
            let top = view.list.logical_scroll_top();
            assert!(top.item_ix > 0 || top.offset_in_item > px(0.0));
        });
    }
}
