//! Asks before a paste Ghostty's rule calls unsafe, showing the text. A sheet
//! rather than a native alert, so long text scrolls and a pane's end takes it down.

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, WeakEntity, Window,
    actions, prelude::*,
};

use super::TerminalPane;
use crate::app::Shortcut;
use crate::components::block_button::{BlockButtonColors, block_button};
use crate::components::sheet::{button_row, sheet_frame, sheet_theme};
use crate::components::sheet_text::SheetText;
use crate::shared_settings::with_hidden_characters_spelled_out;
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::words::t;

const TEXT_MAX_HEIGHT: f32 = 160.0;

pub(crate) const KEY_CONTEXT: &str = "UnsafePaste";

actions!(unsafe_paste, [PasteAnyway, Cancel]);

/// Return pastes, as in Ghostty's own app.
pub(crate) fn shortcuts() -> Vec<Shortcut> {
    vec![
        ("enter", Box::new(PasteAnyway)),
        ("escape", Box::new(Cancel)),
    ]
}

/// Answered, or its pane ended.
pub(crate) struct UnsafePasteSheetClosed;

pub(crate) struct UnsafePasteSheet {
    pane: WeakEntity<TerminalPane>,
    text: String,
    shown_text: SheetText,
    focus_handle: FocusHandle,
    _pane_ended: Subscription,
}

impl EventEmitter<UnsafePasteSheetClosed> for UnsafePasteSheet {}

impl Focusable for UnsafePasteSheet {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl UnsafePasteSheet {
    pub(crate) fn new(
        text: String,
        pane: &Entity<TerminalPane>,
        window: &mut Window,
        cx: &mut Context<UnsafePasteSheet>,
    ) -> UnsafePasteSheet {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let shown_text = SheetText::new(
            "unsafe-paste-text",
            with_hidden_characters_spelled_out(&text.replace("\r\n", "\n")),
            TEXT_MAX_HEIGHT,
            window,
            cx,
        );
        UnsafePasteSheet {
            pane: pane.downgrade(),
            text,
            shown_text,
            focus_handle,
            _pane_ended: cx.observe_release(pane, |_, _, cx| cx.emit(UnsafePasteSheetClosed)),
        }
    }

    fn paste(&mut self, cx: &mut Context<UnsafePasteSheet>) {
        let _pane_ended = self
            .pane
            .update(cx, |pane, cx| pane.paste_unasked(&self.text, cx));
        cx.emit(UnsafePasteSheetClosed);
    }
}

impl Render for UnsafePasteSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = sheet_theme(window);
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let colors = BlockButtonColors {
            background: color(InterfaceColorKey::FieldBackground),
            border: color(InterfaceColorKey::FieldBorder),
            text: color(InterfaceColorKey::TextSecondary),
            hovered_text: color(InterfaceColorKey::Text),
        };
        let default_colors = BlockButtonColors {
            text: color(InterfaceColorKey::Text),
            ..colors
        };
        let cancel = block_button("unsafe-paste-cancel", t!("action-cancel"), None, colors)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(UnsafePasteSheetClosed)));
        let paste = block_button(
            "unsafe-paste-paste",
            t!("paste-unsafe-paste"),
            None,
            default_colors,
        )
        .on_click(cx.listener(|sheet, _, _, cx| sheet.paste(cx)));
        sheet_frame(
            t!("paste-unsafe-title"),
            t!("paste-unsafe-message"),
            self.shown_text.text_box(theme),
            button_row(self.shown_text.more_below_note(theme))
                .child(cancel)
                .child(paste),
            theme,
        )
        .key_context(KEY_CONTEXT)
        .track_focus(&self.focus_handle)
        .on_action(cx.listener(|sheet, _: &PasteAnyway, _, cx| sheet.paste(cx)))
        .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(UnsafePasteSheetClosed)))
    }
}
