//! What a program in the pane reads from and writes to the clipboard.

use gpui::Context;
use multishell_daemon::ClipboardRequest;
use multishell_platform::selection_clipboard;
use multishell_terminal::config::ClipboardAccess;
use multishell_terminal::screen::{ClipboardKind, ClipboardOffer, SelectionOffer};
use multishell_ui::clipboard::{clear_clipboard, copy_text};

use super::TerminalPane;
use super::keyboard::InputSource;

impl TerminalPane {
    /// For the output that follows. The clipboard is read only where the
    /// program could be handed some of it.
    pub(super) fn offer_clipboard(&mut self, request: ClipboardRequest, cx: &mut Context<Self>) {
        let Some(screen) = &self.screen else {
            return;
        };
        let may_read = self.settings.clipboard_read == ClipboardAccess::Allow;
        let is_read_served = request.lists_types
            || (request.reads_contents && (may_read || screen.has_sent_paste_event()));
        let text = is_read_served
            .then(|| self.clipboard_text(InputSource::Helper, cx))
            .flatten();
        let selection = selection_clipboard::EXISTS.then(|| SelectionOffer {
            text: is_read_served
                .then(|| selection_clipboard::read(cx))
                .flatten(),
        });
        let offer = ClipboardOffer {
            text,
            selection,
            may_read,
            may_write: self.settings.clipboard_write == ClipboardAccess::Allow,
        };
        if let Some(screen) = &mut self.screen {
            screen.offer_clipboard(offer);
        }
    }

    pub(super) fn take_clipboard_answer(&mut self, cx: &mut Context<Self>) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        let answer = screen.take_clipboard_answer();
        self.send(answer.replies);
        for copy in answer.copies {
            match copy.destination {
                ClipboardKind::Clipboard if copy.text.is_empty() => clear_clipboard(cx),
                ClipboardKind::Clipboard => copy_text(copy.text, cx),
                ClipboardKind::Selection => selection_clipboard::write(copy.text, cx),
            }
        }
    }
}
