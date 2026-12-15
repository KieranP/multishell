//! The trust question over the window. A sheet rather than a native alert, so
//! it can be withdrawn as the file moves on and its text scrolls.

use gpui::{
    App, Context, Div, EventEmitter, FocusHandle, Focusable, ScrollHandle, SharedString, Window,
    actions, div, prelude::*, px,
};
use multishell_core::model::settings::SharedProjectSettings;

use super::TrustQuestion;
use crate::app::Shortcut;
use crate::components::block_button::{BlockButtonColors, block_button};
use crate::components::sheet::{NOTE_SIZE, button_row, sheet_frame, sheet_theme};
use crate::metrics::HAIRLINE_THICKNESS;
use crate::terminal::MONOSPACED_FAMILY;
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::words::t;

const COVERED_TEXT_MAX_HEIGHT: f32 = 240.0;
const COVERED_TEXT_PADDING: f32 = 8.0;
const COVERED_TEXT_CORNER_RADIUS: f32 = 5.0;

pub(crate) const KEY_CONTEXT: &str = "TrustQuestion";

actions!(trust_question, [Ignore, DecideLater]);

/// Return is the answer that runs nothing; Trust has no key.
pub(crate) fn shortcuts() -> Vec<Shortcut> {
    vec![
        ("enter", Box::new(Ignore)),
        ("escape", Box::new(DecideLater)),
    ]
}

pub(crate) enum TrustSheetEvent {
    Answered {
        is_trusted: bool,
    },
    /// Nothing is stored, so the next turn to the project asks again.
    DecidedLater,
}

pub(crate) struct TrustSheet {
    question: TrustQuestion,
    focus_handle: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<TrustSheetEvent> for TrustSheet {}

impl Focusable for TrustSheet {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TrustSheet {
    pub(crate) fn new(
        question: TrustQuestion,
        window: &mut Window,
        cx: &mut Context<TrustSheet>,
    ) -> TrustSheet {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        // How far the text scrolls is known only once it has been laid out.
        cx.on_next_frame(window, |_, _, cx| cx.notify());
        TrustSheet {
            question,
            focus_handle,
            scroll: ScrollHandle::new(),
        }
    }

    pub(crate) fn question(&self) -> &TrustQuestion {
        &self.question
    }

    fn answer(&mut self, is_trusted: bool, cx: &mut Context<TrustSheet>) {
        cx.emit(TrustSheetEvent::Answered { is_trusted });
    }

    /// Text padded with blank lines would otherwise end, to the eye, where
    /// the box does.
    fn has_text_below(&self) -> bool {
        has_text_below(
            f32::from(self.scroll.offset().y),
            f32::from(self.scroll.max_offset().y),
        )
    }
}

/// `offset` runs from zero at the top down to `-max_offset` at the end.
fn has_text_below(offset: f32, max_offset: f32) -> bool {
    max_offset + offset > 1.0
}

impl Render for TrustSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = sheet_theme(window);
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let colors = BlockButtonColors {
            background: color(InterfaceColorKey::FieldBackground),
            border: color(InterfaceColorKey::FieldBorder),
            text: color(InterfaceColorKey::TextSecondary),
            hovered_text: color(InterfaceColorKey::Text),
        };
        let covered = div()
            .id("trust-covered-text")
            .debug_selector(|| "trust-covered-text".to_owned())
            .max_h(px(COVERED_TEXT_MAX_HEIGHT))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(COVERED_TEXT_PADDING))
            .rounded(px(COVERED_TEXT_CORNER_RADIUS))
            .bg(color(InterfaceColorKey::FieldBackground))
            .border(px(HAIRLINE_THICKNESS))
            .border_color(color(InterfaceColorKey::FieldBorder))
            .font_family(MONOSPACED_FAMILY)
            .text_size(px(NOTE_SIZE))
            .text_color(color(InterfaceColorKey::FieldText))
            .child(SharedString::from(self.question.covered_text.clone()));
        let more_below: Option<Div> = self.has_text_below().then(|| {
            div()
                .debug_selector(|| "trust-more-below".to_owned())
                .text_size(px(NOTE_SIZE))
                .text_color(color(InterfaceColorKey::TextSecondary))
                .child(SharedString::from(t!("shared-settings-more-below")))
        });
        let later = block_button("trust-later", t!("dialog-decide-later"), None, colors)
            .debug_selector(|| "trust-later".to_owned())
            .on_click(cx.listener(|_, _, _, cx| cx.emit(TrustSheetEvent::DecidedLater)));
        let trust = block_button("trust-trust", t!("shared-settings-trust"), None, colors)
            .debug_selector(|| "trust-trust".to_owned())
            .on_click(cx.listener(|sheet, _, _, cx| sheet.answer(true, cx)));
        let default_colors = BlockButtonColors {
            text: color(InterfaceColorKey::Text),
            ..colors
        };
        let ignore = block_button(
            "trust-ignore",
            t!("shared-settings-decline"),
            None,
            default_colors,
        )
        .debug_selector(|| "trust-ignore".to_owned())
        .on_click(cx.listener(|sheet, _, _, cx| sheet.answer(false, cx)));
        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|sheet, _: &Ignore, _, cx| sheet.answer(false, cx)))
            .on_action(cx.listener(|_, _: &DecideLater, _, cx| {
                cx.emit(TrustSheetEvent::DecidedLater);
            }))
            .child(
                sheet_frame(
                    t!(
                        "shared-settings-title",
                        project = self.question.project_name.as_str(),
                        file = SharedProjectSettings::FILE_NAME
                    ),
                    t!("shared-settings-message"),
                    theme,
                )
                .child(covered)
                .child(
                    button_row(more_below)
                        .child(later)
                        .child(trust)
                        .child(ignore),
                ),
            )
    }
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
