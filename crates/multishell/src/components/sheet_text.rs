//! Text a sheet asks about, in a box that scrolls and says so while its end
//! is out of sight.

use gpui::{Context, Div, ScrollHandle, SharedString, Stateful, Window, div, prelude::*, px};

use crate::appearance::MONOSPACED_FAMILY;
use crate::components::screen_reader::{ScreenReaderText, read_text};
use crate::components::sheet::NOTE_SIZE;
use crate::metrics::HAIRLINE_THICKNESS;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

const PADDING: f32 = 8.0;
const CORNER_RADIUS: f32 = 5.0;

pub(crate) struct SheetText {
    id: &'static str,
    text: SharedString,
    max_height: f32,
    scroll: ScrollHandle,
}

impl SheetText {
    /// `id` finds the box in a test.
    pub(crate) fn new<V: 'static>(
        id: &'static str,
        text: String,
        max_height: f32,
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
            max_height,
            scroll: ScrollHandle::new(),
        }
    }

    pub(crate) fn text_box(&self, theme: &Theme) -> Stateful<Div> {
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let id = self.id;
        div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .reads_as(self.text.clone())
            .min_h_0()
            .max_h(px(self.max_height))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(PADDING))
            .rounded(px(CORNER_RADIUS))
            .bg(color(InterfaceColorKey::FieldBackground))
            .border(px(HAIRLINE_THICKNESS))
            .border_color(color(InterfaceColorKey::FieldBorder))
            .font_family(MONOSPACED_FAMILY)
            .text_size(px(NOTE_SIZE))
            .text_color(color(InterfaceColorKey::FieldText))
            .child(self.text.clone())
    }

    /// Text padded with blank lines would otherwise end, to the eye, where
    /// the box does.
    pub(crate) fn more_below_note(&self, theme: &Theme) -> Option<Div> {
        let has_text_below = has_text_below(
            f32::from(self.scroll.offset().y),
            f32::from(self.scroll.max_offset().y),
        );
        has_text_below.then(|| {
            div()
                .text_size(px(NOTE_SIZE))
                .text_color(theme.interface_color(
                    InterfaceColorKey::TextSecondary,
                    InterfaceSection::QuickSwitcher,
                ))
                .child(
                    read_text("sheet-more-below", t!("sheet-more-below"))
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
