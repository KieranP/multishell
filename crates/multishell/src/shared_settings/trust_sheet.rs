//! The trust question over the window. A sheet rather than a native alert, so
//! it can be withdrawn as the file moves on and its text scrolls.

use gpui::{App, Context, EventEmitter, FocusHandle, Focusable, Window, actions, prelude::*};
use multishell_core::model::settings::SharedProjectSettings;

use super::TrustQuestion;
use crate::app::Shortcut;
use crate::components::block_button::{BlockButtonColors, block_button};
use crate::components::sheet::{button_row, sheet_frame, sheet_theme};
use crate::components::sheet_text::SheetText;
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::words::t;

const COVERED_TEXT_MAX_HEIGHT: f32 = 240.0;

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
    covered_text: SheetText,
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
        let covered_text = SheetText::new(
            "trust-covered-text",
            question.covered_text.clone(),
            COVERED_TEXT_MAX_HEIGHT,
            window,
            cx,
        );
        TrustSheet {
            question,
            focus_handle,
            covered_text,
        }
    }

    pub(crate) fn question(&self) -> &TrustQuestion {
        &self.question
    }

    fn answer(&mut self, is_trusted: bool, cx: &mut Context<TrustSheet>) {
        cx.emit(TrustSheetEvent::Answered { is_trusted });
    }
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
        let later = block_button("trust-later", t!("dialog-decide-later"), None, colors)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(TrustSheetEvent::DecidedLater)));
        let trust = block_button("trust-trust", t!("shared-settings-trust"), None, colors)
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
        .on_click(cx.listener(|sheet, _, _, cx| sheet.answer(false, cx)));
        sheet_frame(
            t!(
                "shared-settings-title",
                project = self.question.project_name.as_str(),
                file = SharedProjectSettings::FILE_NAME
            ),
            t!("shared-settings-message"),
            self.covered_text.text_box(theme),
            button_row(self.covered_text.more_below_note(theme))
                .child(later)
                .child(trust)
                .child(ignore),
            theme,
        )
        .key_context(KEY_CONTEXT)
        .track_focus(&self.focus_handle)
        .on_action(cx.listener(|sheet, _: &Ignore, _, cx| sheet.answer(false, cx)))
        .on_action(cx.listener(|_, _: &DecideLater, _, cx| {
            cx.emit(TrustSheetEvent::DecidedLater);
        }))
    }
}
