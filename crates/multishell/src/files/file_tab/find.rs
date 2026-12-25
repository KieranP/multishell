//! Find in a file tab: the rows shown searched, in Split the file on disk's
//! side, or the rendered page's text. See docs/design/files/file-tabs.md.

use gpui::{App, Context, Window};
use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_ui::components::find_bar::MatchCount;

use super::super::all_changes::found_across;
use super::super::diff::change_steps::BarRefusal;
use super::super::diff::text_selection::TextPoint;
use super::super::file_reads::shows_split;
use super::{FileTab, Shown};
use crate::find::{FindBarReport, HasFindBar, OpenFindField, taken_once};

impl HasFindBar for FileTab {
    fn open_find_field(&self) -> Option<&OpenFindField> {
        self.find_field.as_ref()
    }

    fn find_field_slot(&mut self) -> &mut Option<OpenFindField> {
        &mut self.find_field
    }

    fn find_text(&self) -> &str {
        &self.find.text
    }

    fn search_typed_text(&mut self, text: &str, cx: &mut Context<FileTab>) {
        self.go_to = None;
        self.search(text, true, cx);
    }

    fn step_find(&mut self, direction: CycleDirection, cx: &mut Context<FileTab>) {
        self.go_to = None;
        self.find.step(direction);
        self.show_found_match(cx);
        cx.notify();
    }

    fn forget_matches(&mut self) {
        self.find.keep_text_alone();
        self.is_find_field_owed_keyboard = false;
        self.go_to = None;
    }

    fn show_find_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<FileTab>) {
        let field = self.bring_up_find_field(window, cx);
        field.update(cx, |field, cx| field.set_text(text, cx));
        self.search(text, true, cx);
    }
}

impl FileTab {
    pub(crate) fn refusal_to_find(&self, cx: &App) -> Option<BarRefusal> {
        let in_browser = || {
            self.shows_page_in_browser(cx)
                .then_some(BarRefusal::ShowsRenderedPage)
        };
        self.refusal_to_act_on_rows().or_else(in_browser)
    }

    /// Not over an image or a browser's page. Before the file is read, and over a notice, the
    /// find is for the rows a later read may bring.
    pub(crate) fn takes_find(&self, cx: &App) -> bool {
        !matches!(self.shown, Shown::Image(_)) && !self.shows_page_in_browser(cx)
    }

    /// None is drawn over an image, a notice or a browser's page, though a find kept over
    /// the last two comes back with the rows.
    pub(in crate::files) fn draws_find_bar(&self, cx: &App) -> bool {
        self.find_field.is_some()
            && matches!(self.shown, Shown::Text(_) | Shown::Nothing)
            && !self.shows_page_in_browser(cx)
    }

    pub(crate) fn find_bar_report(&self, cx: &App) -> Option<FindBarReport> {
        self.draws_find_bar(cx).then(|| {
            let count = self.holds_searched_text(cx).then(|| self.find.count());
            FindBarReport::new(&self.find.text, count)
        })
    }

    /// Before a draw: an image ends the find, and a field no bar is drawn for has no keyboard.
    pub(in crate::files) fn settle_find_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) {
        let Some(field) = self.find_field().cloned() else {
            return;
        };
        if matches!(self.shown, Shown::Image(_)) {
            self.close_find_where_it_is(window, cx);
        } else if !self.draws_find_bar(cx) {
            if self.is_find_field_focused(window, cx) {
                window.focus(&self.focus_handle, cx);
            }
        } else if std::mem::take(&mut self.is_find_field_owed_keyboard)
            && self.focus_handle.is_focused(window)
        {
            field.update(cx, |field, cx| field.take_keyboard(window, cx));
        }
    }

    fn holds_searched_text(&self, cx: &App) -> bool {
        let is_page = self.finds_in_page || self.shows_page(cx);
        self.shows_text() && (!is_page || self.searched_page_text(cx).is_some())
    }

    pub(in crate::files) fn find_count(&self, cx: &App) -> Option<MatchCount> {
        self.find
            .shown_count()
            .filter(|_| self.holds_searched_text(cx))
    }

    /// Cmd+F, which finds the selected text the first time it is asked.
    pub(crate) fn open_find_on_selection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) {
        if !self.is_find_field_focused(window, cx)
            && let Some(text) =
                taken_once(self.selected_text_to_find(cx), &mut self.taken_find_text)
            && text != self.find.text
        {
            self.show_find_text(&text, window, cx);
        }
        self.open_find(window, cx);
    }

    pub(in crate::files) fn open_find(&mut self, window: &mut Window, cx: &mut Context<FileTab>) {
        let was_up = self.find_field.is_some();
        let field = self.bring_up_find_field(window, cx);
        self.is_find_field_owed_keyboard = !self.draws_find_bar(cx);
        if self.is_find_field_owed_keyboard {
            window.focus(&self.focus_handle, cx);
        } else {
            field.update(cx, |field, cx| field.take_keyboard(window, cx));
        }
        if !was_up {
            self.search_again(true, cx);
        }
        cx.notify();
    }

    pub(in crate::files) fn search_again(&mut self, is_new_text: bool, cx: &mut Context<FileTab>) {
        if self.find_field.is_some() && !self.find.text.is_empty() {
            let text = self.find.text.clone();
            self.search(&text, is_new_text, cx);
        }
    }

    fn search(&mut self, text: &str, is_new_text: bool, cx: &mut Context<FileTab>) {
        let is_new_text = self.turn_find_to_shown_side(cx) || is_new_text;
        if self.finds_in_page {
            self.search_page(text, is_new_text, cx);
        } else {
            self.turn_find_to_shown_layout(cx);
            let rows = self.shown.searched_rows(cx);
            self.find.search(text, rows, is_new_text);
        }
        if is_new_text {
            self.is_new_find_awaiting_rows = !self.shows_text();
            self.show_found_match(cx);
        }
        cx.notify();
    }

    pub(super) fn find_in_shown_layout(&mut self, cx: &mut Context<FileTab>) {
        if let Shown::Text(rows) = &self.shown
            && !self.finds_in_page
            && shows_split(rows, cx) != self.finds_in_split
        {
            self.search_again(false, cx);
        }
    }

    /// A switch of layout, or a re-read that changes whether one is offered, keeps the selected
    /// match by its line, whose row number is another line's there.
    fn turn_find_to_shown_layout(&mut self, cx: &App) {
        let Shown::Text(rows) = &self.shown else {
            return;
        };
        let is_split = shows_split(rows, cx);
        let was_split = std::mem::replace(&mut self.finds_in_split, is_split);
        if was_split == is_split {
            return;
        }
        let moved = self.find.selected_match().and_then(|found| {
            let point = TextPoint {
                row: found.at,
                offset: found.range.start,
            };
            found_across(rows, was_split, point)
        });
        if let Some(moved) = moved {
            self.find.move_selected(moved.row, moved.offset);
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::Entity;
    use multishell_core::model::settings::{FileTabLayout, ShortcutOverrides, ShortcutPlatform};
    use multishell_ui::theme::InterfaceSection;

    use super::super::super::notice::Notice;
    use super::super::Built;
    use super::super::tests::{
        bind_the_find_field, choose_layout, edited_rows, in_gutter, is_tab_focused, shown_tab,
        three_rows,
    };
    use super::*;
    use crate::themes::test_support::assert_focused_field_takes_a_chosen_theme;

    #[gpui::test]
    fn an_open_find_field_takes_a_theme_chosen_over_it(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);
        view.update_in(cx, |view, window, cx| {
            view.show_find_text("absent", window, cx);
            view.open_find(window, cx);
        });

        assert_focused_field_takes_a_chosen_theme(InterfaceSection::FindBar, cx);
    }

    #[gpui::test]
    fn on_linux_the_find_keys_of_a_pane_step_through_a_file_too(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);
        cx.update(|_, cx| {
            crate::app::bind_keys(&ShortcutOverrides::on(ShortcutPlatform::Linux), &[], cx);
        });
        let selected = |cx: &mut gpui::VisualTestContext| {
            let report = view.read_with(cx, |view, cx| view.find_bar_report(cx));
            report.unwrap().selected
        };
        cx.simulate_keystrokes("ctrl-f");
        cx.simulate_input("points");
        cx.run_until_parked();
        assert_eq!(selected(cx), Some(0));
        cx.simulate_keystrokes("ctrl-shift-g");
        assert_eq!(selected(cx), Some(1));
        cx.simulate_keystrokes("ctrl-shift-h");
        assert_eq!(selected(cx), Some(0));
    }

    #[gpui::test]
    fn a_helpers_find_counts_steps_and_closes_without_moving_the_keyboard(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        let report = |cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |view, cx| view.find_bar_report(cx))
        };

        view.update_in(cx, |view, window, cx| {
            view.show_find_text("points", window, cx);
        });
        cx.run_until_parked();
        let opened = FindBarReport {
            text: "points".to_owned(),
            total: Some(2),
            selected: Some(0),
        };
        assert_eq!(report(cx), Some(opened.clone()));
        assert!(is_tab_focused(&view, cx));

        view.update(cx, |view, cx| view.step_find(CycleDirection::Next, cx));
        let stepped = FindBarReport {
            selected: Some(1),
            ..opened
        };
        assert_eq!(report(cx), Some(stepped));

        view.update_in(cx, |view, window, cx| {
            window.blur(cx);
            view.close_find_where_it_is(window, cx);
        });
        assert_eq!(report(cx), None);
        assert!(!is_tab_focused(&view, cx));
    }

    #[gpui::test]
    fn a_find_kept_over_a_notice_is_not_reported_though_its_bar_text_stays(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        view.update_in(cx, |view, window, cx| {
            view.show_find_text("points", window, cx);
            view.shown = Shown::Notice(Notice::binary(3));
        });

        let (report, text, refusal) = view.read_with(cx, |view, cx| {
            (
                view.find_bar_report(cx),
                view.find_bar_text().map(str::to_owned),
                view.refusal_to_act_on_rows(),
            )
        });

        assert_eq!(report, None);
        assert_eq!(text.as_deref(), Some("points"));
        assert_eq!(refusal, Some(BarRefusal::ShowsNotice));
    }

    #[gpui::test]
    fn find_takes_the_selected_text_once_and_shift_return_steps_back(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        bind_the_find_field(cx);
        let found = |cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |view, _| (view.find.text.clone(), view.find.selected))
        };
        let on_first = in_gutter(&view, 0, cx);
        cx.simulate_click(on_first, gpui::Modifiers::none());
        cx.simulate_keystrokes("shift-right shift-right shift-right cmd-f");
        assert_eq!(found(cx), ("poi".to_owned(), Some(0)));

        cx.simulate_keystrokes("enter");
        assert_eq!(found(cx).1, Some(1));
        cx.simulate_keystrokes("shift-enter");
        assert_eq!(found(cx).1, Some(0));

        cx.simulate_keystrokes("escape cmd-f");
        assert_eq!(found(cx), ("poi".to_owned(), Some(0)));
    }

    #[gpui::test]
    fn a_closed_finds_text_finds_nothing_until_cmd_f_brings_it_back_selected(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        bind_the_find_field(cx);
        let found = |cx: &mut gpui::VisualTestContext| {
            let of = |view: &FileTab| (view.find.matches.len(), view.find.selected);
            view.read_with(cx, |view, _| of(view))
        };
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("points");
        cx.simulate_keystrokes("enter");
        assert_eq!(found(cx), (2, Some(1)));

        cx.simulate_keystrokes("escape");
        view.update(cx, |view, cx| {
            view.land(Built::Text(three_rows()), false, cx);
            view.drop_selection();
        });
        assert_eq!(found(cx), (0, None));

        cx.simulate_keystrokes("cmd-f");
        assert_eq!(found(cx), (2, Some(0)));
        cx.simulate_input("other");
        assert_eq!(
            view.read_with(cx, |view, _| view.find.text.clone()),
            "other"
        );
    }

    #[gpui::test]
    fn find_asked_again_from_the_tab_selects_the_bars_text(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);
        bind_the_find_field(cx);
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("oth");
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("er");
        assert_eq!(
            view.read_with(cx, |view, _| view.find.text.clone()),
            "other"
        );

        view.update_in(cx, |view, window, cx| window.focus(&view.focus_handle, cx));
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("poi");

        assert_eq!(view.read_with(cx, |view, _| view.find.text.clone()), "poi");
    }

    #[gpui::test]
    fn find_takes_the_selected_text_with_the_keyboard_elsewhere_and_its_close_gives_it_the_tab(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, cx) = shown_tab(cx);
        let on_first = in_gutter(&view, 0, cx);
        cx.simulate_click(on_first, gpui::Modifiers::none());
        cx.simulate_keystrokes("shift-right shift-right shift-right");

        view.update_in(cx, |view, window, cx| {
            window.blur(cx);
            view.open_find_on_selection(window, cx);
        });
        assert_eq!(view.read_with(cx, |view, _| view.find.text.clone()), "poi");

        view.update_in(cx, |view, window, cx| {
            window.blur(cx);
            view.close_find(window, cx);
        });
        assert!(is_tab_focused(&view, cx));
    }

    #[gpui::test]
    fn find_over_the_chosen_match_keeps_the_place_among_the_matches(cx: &mut gpui::TestAppContext) {
        let (view, cx) = shown_tab(cx);
        bind_the_find_field(cx);
        cx.simulate_keystrokes("cmd-f");
        cx.simulate_input("points");
        cx.simulate_keystrokes("enter");
        let on_second = in_gutter(&view, 2, cx);
        let right = gpui::MouseButton::Right;
        cx.simulate_mouse_down(on_second, right, gpui::Modifiers::none());
        cx.simulate_mouse_up(on_second, right, gpui::Modifiers::none());

        cx.simulate_keystrokes("cmd-f");

        assert_eq!(view.read_with(cx, |view, _| view.find.selected), Some(1));
    }

    /// The found line's number, and whether every match is on a row shown that has the text.
    fn found_line(view: &Entity<FileTab>, cx: &mut gpui::VisualTestContext) -> (u32, bool) {
        view.read_with(cx, |view, cx| {
            let rows = view.shown.searched_rows(cx);
            let matches = &view.find.matches;
            let selected = view.find.selected_match().unwrap();
            let has_text = matches.iter().all(|it| rows[it.at].text == "same");
            (rows[selected.at].new_number.unwrap(), has_text)
        })
    }

    fn found_on_line_150(
        cx: &mut gpui::TestAppContext,
    ) -> (
        Entity<FileTab>,
        tempfile::TempDir,
        &mut gpui::VisualTestContext,
    ) {
        let folder = tempfile::tempdir().unwrap();
        let (store, _) = multishell_core::store::WorkspaceStore::restored_from(
            multishell_core::store::StateFile::new(folder.path().join("state.json")),
        );
        cx.update(|cx| crate::workspace_state::set_store_for_test(store, cx));
        let (view, cx) = shown_tab(cx);
        view.update_in(cx, |view, window, cx| {
            view.land(Built::Text(edited_rows()), false, cx);
            view.show_find_text("same", window, cx);
            assert!(view.find.select_at(150, 0));
        });
        assert_eq!(found_line(&view, cx), (150, true));
        (view, folder, cx)
    }

    #[gpui::test]
    fn find_and_the_arrows_work_on_the_rows_and_changes_the_tab_holds_without_a_copy(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, _folder, cx) = found_on_line_150(cx);
        for layout in [FileTabLayout::Unified, FileTabLayout::Split] {
            choose_layout(layout, cx);

            view.read_with(cx, |view, cx| {
                let Shown::Text(held) = &view.shown else {
                    panic!("{layout:?} shows no text");
                };
                let held = match layout {
                    FileTabLayout::Split => &held.split.as_ref().unwrap().on_disk,
                    FileTabLayout::Unified => &held.unified,
                };
                let searched = view.shown.searched_rows(cx);
                assert_eq!(searched.as_ptr(), held.as_ptr(), "{layout:?}");
                let changes = [view.shown_changes(cx), view.shown_changes(cx)];
                assert_eq!(changes[0].len(), 1);
                assert_eq!(changes[0].as_ptr(), changes[1].as_ptr(), "{layout:?}");
            });
        }
    }

    #[gpui::test]
    fn finds_selected_match_keeps_its_line_through_a_switch_of_layout_and_back(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, _folder, cx) = found_on_line_150(cx);

        choose_layout(FileTabLayout::Split, cx);
        assert_eq!(found_line(&view, cx), (150, true));

        choose_layout(FileTabLayout::Unified, cx);
        assert_eq!(found_line(&view, cx), (150, true));
    }

    #[gpui::test]
    fn finds_selected_match_keeps_its_line_through_a_switch_of_layout_while_its_tab_is_hidden(
        cx: &mut gpui::TestAppContext,
    ) {
        let (view, _folder, cx) = found_on_line_150(cx);
        view.update(cx, |view, cx| {
            view.set_in_front(true, cx);
            view.set_in_front(false, cx);
            assert!(matches!(view.shown, Shown::Nothing));
        });

        choose_layout(FileTabLayout::Split, cx);
        view.update(cx, |view, cx| {
            view.land(Built::Text(edited_rows()), false, cx);
        });

        assert_eq!(found_line(&view, cx), (150, true));
    }
}
