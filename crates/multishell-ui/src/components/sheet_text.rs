//! Text a sheet asks about, in a box that scrolls and says so while its end
//! is out of sight.

use gpui::{
    App, Axis, Context, Div, ScrollHandle, SharedString, Stateful, Window, div, prelude::*, px,
};

use crate::appearance::code_font;
use crate::components::screen_reader::{ScreenReaderText, read_text};
use crate::components::scroll_bar::{fitted_under_scroll_bar, scroll_bar};
use crate::components::sheet::{NOTE_SIZE, sheet_color};
use crate::control_words::ControlWords;
use crate::metrics::{HAIRLINE_THICKNESS, native_code_line_height};
use crate::theme::{InterfaceColorKey, Theme};

const PADDING: f32 = 8.0;
const CORNER_RADIUS: f32 = 5.0;
/// AppKit's small system font size.
const PREVIEW_TEXT_SIZE: f32 = 11.0;

#[derive(Clone, Copy, Debug)]
pub enum SheetTextStyle {
    /// As tall as its text, up to a height.
    UpTo(f32),
    /// As an AppKit alert shows text: small, in a box one height whatever it holds.
    Preview(f32),
}

pub struct SheetText {
    id: &'static str,
    text: SharedString,
    more_below: SharedString,
    style: SheetTextStyle,
    scroll: ScrollHandle,
}

impl SheetText {
    /// `id` finds the box in a test.
    pub fn new<V: 'static>(
        id: &'static str,
        text: String,
        style: SheetTextStyle,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> SheetText {
        // How far the text scrolls is known only once it has been laid out.
        cx.on_next_frame(window, |_, _, cx| cx.notify());
        cx.observe_window_bounds(window, |_, window, cx| {
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        })
        .detach();
        SheetText {
            id,
            text: text.into(),
            more_below: cx.global::<ControlWords>().more_below.clone().into(),
            style,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn text_box(&self, theme: &Theme, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        let color = |key| sheet_color(theme, key);
        let id = self.id;
        let bar = scroll_bar(
            "sheet-text-scroll-bar",
            Axis::Vertical,
            self.scroll.clone(),
            color(InterfaceColorKey::TextSecondary),
            window,
            cx,
        );
        let text = div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .reads_as(self.text.clone())
            .min_h_0()
            .map(|text| match self.style {
                SheetTextStyle::UpTo(height) => text.max_h(px(height)).text_size(px(NOTE_SIZE)),
                SheetTextStyle::Preview(height) => text
                    .h(px(height))
                    .text_size(px(PREVIEW_TEXT_SIZE))
                    .line_height(px(native_code_line_height(PREVIEW_TEXT_SIZE))),
            })
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(PADDING))
            .rounded(px(CORNER_RADIUS))
            .bg(color(InterfaceColorKey::FieldBackground))
            .border(px(HAIRLINE_THICKNESS))
            .border_color(color(InterfaceColorKey::FieldBorder))
            .font(code_font())
            .text_color(color(InterfaceColorKey::FieldText))
            .child(self.text.clone());
        fitted_under_scroll_bar(text, Some(bar)).id("sheet-text-and-bar")
    }

    /// Text padded with blank lines would otherwise end, to the eye, where
    /// the box does.
    pub fn more_below_note(&self, theme: &Theme) -> Option<Div> {
        let has_text_below = has_text_below(
            f32::from(self.scroll.offset().y),
            f32::from(self.scroll.max_offset().y),
        );
        has_text_below.then(|| {
            div()
                .text_size(px(NOTE_SIZE))
                .text_color(sheet_color(theme, InterfaceColorKey::TextSecondary))
                .child(
                    read_text("sheet-more-below", self.more_below.clone())
                        .debug_selector(|| "sheet-more-below".to_owned()),
                )
        })
    }
}

/// `offset` runs from zero at the top down to `-max_offset` at the end.
fn has_text_below(offset: f32, max_offset: f32) -> bool {
    max_offset + offset > 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_below_the_box_is_told_of_until_it_is_scrolled_to_its_end() {
        assert!(!has_text_below(0.0, 0.0));
        assert!(has_text_below(0.0, 300.0));
        assert!(has_text_below(-150.0, 300.0));
        assert!(!has_text_below(-300.0, 300.0));
    }
}
