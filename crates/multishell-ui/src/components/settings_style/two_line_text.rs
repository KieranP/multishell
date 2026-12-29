//! Text wrapped to two lines at most, the second cut in its middle so that a
//! path or a command keeps its end. GPUI cuts in the middle on one line only.

use gpui::{
    App, IndentAdjustment, IntoElement, LineFragment, LineWrapper, Pixels, RenderOnce,
    SharedString, TruncateFrom, Window, div, prelude::*, px,
};

use super::controls::CONTROL_LINE_HEIGHT;
use super::form::CONTROL_TEXT_SIZE;

const ELLIPSIS: &str = "\u{2026}";

#[derive(IntoElement)]
pub struct TwoLineText {
    pub text: SharedString,
    pub width: Pixels,
}

impl RenderOnce for TwoLineText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let size = px(CONTROL_TEXT_SIZE);
        let font = window.text_style().font();
        let mut wrapper = cx.text_system().line_wrapper(font, size);
        div()
            .flex()
            .flex_col()
            .text_size(size)
            .line_height(px(CONTROL_LINE_HEIGHT))
            .whitespace_nowrap()
            .children(two_lines(&self.text, self.width, &mut wrapper))
    }
}

fn two_lines(text: &str, width: Pixels, wrapper: &mut LineWrapper) -> Vec<String> {
    let first_end = wrapper
        .wrap_line(
            &[LineFragment::text(text)],
            width,
            IndentAdjustment::NoIndent,
        )
        .next()
        .map(|it| it.ix);
    let Some((first, rest)) = first_end.and_then(|end| text.split_at_checked(end)) else {
        return vec![text.to_owned()];
    };
    let second = match wrapper.truncation_range(rest, width, ELLIPSIS, TruncateFrom::Middle) {
        Some(cut) => {
            let before = rest.get(..cut.start).unwrap_or_default();
            let after = rest.get(cut.end..).unwrap_or_default();
            format!("{before}{ELLIPSIS}{after}")
        }
        None => rest.to_owned(),
    };
    vec![first.trim_end().to_owned(), second]
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, font};

    use super::*;

    fn lines(text: &str) -> Vec<String> {
        let cx = TestAppContext::single();
        cx.update(|cx| {
            let mut wrapper = cx
                .text_system()
                .line_wrapper(font(".SystemUIFont"), px(CONTROL_TEXT_SIZE));
            two_lines(text, px(140.0), &mut wrapper)
        })
    }

    #[test]
    fn text_that_fits_one_line_is_kept_on_it() {
        assert_eq!(lines("On"), ["On"]);
    }

    #[test]
    fn text_that_fits_two_lines_breaks_between_words_and_is_kept_whole() {
        let lines = lines("a command of several words");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines.join(" "), "a command of several words");
    }

    #[test]
    fn the_second_line_of_longer_text_is_cut_in_its_middle_and_keeps_the_end() {
        let lines = lines("/opt/homebrew/opt/fish-nightly/bin/with/more/folders/fish (gone)");
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("/opt"), "{lines:?}");
        assert!(!lines[0].contains(ELLIPSIS), "{lines:?}");
        assert!(lines[1].contains(ELLIPSIS), "{lines:?}");
        assert!(lines[1].ends_with("e)"), "{lines:?}");
    }
}
