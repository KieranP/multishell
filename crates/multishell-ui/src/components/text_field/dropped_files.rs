//! Files dropped on a field, whose paths are typed where they fall.
//! See docs/design/shortcuts.md.

use gpui::{Context, ExternalPaths, Window};

use super::TextField;

impl TextField {
    /// As AppKit's fields type them: unquoted, a line each. A path that is not
    /// UTF-8 is left out.
    pub(super) fn take_dropped_files(
        &mut self,
        files: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<TextField>,
    ) {
        let paths: Vec<&str> = files.paths().iter().filter_map(|it| it.to_str()).collect();
        if paths.is_empty() {
            return;
        }
        let at = self.offset_at(window.mouse_position());
        window.focus(&self.focus_handle, cx);
        self.edit(|edited| edited.replace(Some(at..at), &paths.join("\n")), cx);
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use gpui::{ExternalPaths, FileDropEvent, TestAppContext, VisualTestContext, point, px};

    use super::super::tests::{caret_of, narrow_field, place_of, text_of};
    use super::super::*;

    fn drop_at(position: Point<Pixels>, paths: &[&str], cx: &mut VisualTestContext) {
        let paths = ExternalPaths(paths.iter().map(PathBuf::from).collect());
        cx.simulate_event(FileDropEvent::Entered { position, paths });
        cx.simulate_event(FileDropEvent::Submit { position });
    }

    #[test]
    fn a_files_path_is_typed_unquoted_where_it_was_dropped_and_the_field_takes_the_keyboard() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field);
        field.update(cx, |field, cx| field.set_text("abcd", cx));
        cx.update(|window, cx| window.blur(cx));
        cx.run_until_parked();
        let before_c = place_of(2, &field, cx) - point(px(2.0), px(0.0));

        drop_at(before_c, &["/drops/it's one.png"], cx);

        assert_eq!(text_of(&field, cx), "ab/drops/it's one.pngcd");
        assert_eq!(caret_of(&field, cx), "ab/drops/it's one.png".len());
        assert!(cx.update(|window, cx| field.focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("secondary-z");
        assert_eq!(text_of(&field, cx), "abcd");
    }

    #[test]
    fn several_files_go_a_line_each_or_a_space_apart_on_one_line() {
        for (is_multi_line, typed) in [(true, "/a\n/b"), (false, "/a /b")] {
            let mut cx = TestAppContext::single();
            let (field, cx) = narrow_field(&mut cx, move |field| match is_multi_line {
                true => field.multi_line(3..=8),
                false => field.with_placeholder("Filter".into()),
            });
            let center = field.read_with(cx, |field, _| field.last_bounds.unwrap().center());

            drop_at(center, &["/a", "/b"], cx);

            assert_eq!(text_of(&field, cx), typed);
        }
    }

    #[test]
    fn a_read_only_field_takes_no_file_and_no_keyboard() {
        let mut cx = TestAppContext::single();
        let (field, cx) = narrow_field(&mut cx, |field| field);
        field.update(cx, |field, cx| {
            field.set_text("abcd", cx);
            field.set_read_only(true, cx);
        });
        cx.update(|window, cx| window.blur(cx));
        cx.run_until_parked();
        let at = place_of(2, &field, cx);

        drop_at(at, &["/a"], cx);

        assert_eq!(text_of(&field, cx), "abcd");
        assert!(!cx.update(|window, cx| field.focus_handle(cx).is_focused(window)));
    }
}
