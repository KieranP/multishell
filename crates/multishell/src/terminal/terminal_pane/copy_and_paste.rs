//! The user's own copying and pasting in a pane. See docs/design/terminals/paste-and-drop.md.

use std::path::PathBuf;

use gpui::{ClipboardEntry, ClipboardItem, Context};
use libghostty_vt::terminal::ScrollViewport;
use multishell_platform::{copied_images, selection_clipboard};
use multishell_terminal::screen::ClipboardKind;
use multishell_ui::clipboard::copy_text;

use super::early_input::EarlyInput;
use super::keyboard::InputSource;
use super::{TerminalPane, TerminalPaneEvent};
use crate::terminal::pasted_images;

impl TerminalPane {
    pub(super) fn copy_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let text = self
            .screen
            .as_ref()
            .and_then(|screen| screen.text_to_copy());
        let is_copied = copy(text, cx);
        if is_copied
            && self.settings.copy_clears_selection
            && let Some(screen) = &mut self.screen
        {
            screen.clear_selection();
            cx.notify();
        }
        is_copied
    }

    pub(super) fn copy_and_clear_selection(&mut self, cx: &mut Context<Self>) {
        self.copy_selection(cx);
        if let Some(screen) = &mut self.screen {
            screen.clear_selection();
        }
    }

    /// Ghostty's `copy-on-select`, done as the drag ends rather than at
    /// each move.
    pub(super) fn copy_on_select(&mut self, cx: &mut Context<Self>) {
        let copy_on_select = self.settings.copy_on_select;
        if !copy_on_select.copies_to_clipboard() && !copy_on_select.copies_to_primary() {
            return;
        }
        let Some(text) = self
            .screen
            .as_ref()
            .and_then(|screen| screen.text_to_copy())
        else {
            return;
        };
        if copy_on_select.copies_to_primary() {
            selection_clipboard::write(text.clone(), cx);
        }
        if copy_on_select.copies_to_clipboard() {
            copy_text(text, cx);
        }
    }

    pub(super) fn paste_from_clipboard(
        &mut self,
        source: InputSource,
        cx: &mut Context<Self>,
    ) -> bool {
        let text = self.clipboard_text(source, cx);
        self.paste_copied(text, ClipboardKind::Clipboard, cx)
    }

    /// The user's own paste key or middle click. A program that hears of
    /// pastes reads the text itself, so there is nothing to judge unsafe.
    pub(super) fn paste_copied(
        &mut self,
        text: Option<String>,
        origin: ClipboardKind,
        cx: &mut Context<Self>,
    ) -> bool {
        let event = text
            .is_some()
            .then(|| self.screen.as_mut()?.encode_paste_event(origin))
            .flatten();
        let Some(event) = event else {
            return self.paste(text, cx);
        };
        self.send(event);
        cx.notify();
        true
    }

    pub(super) fn paste(&mut self, text: Option<String>, cx: &mut Context<Self>) -> bool {
        let Some(text) = text else {
            return false;
        };
        if self.awaits_shell() {
            return self.keep_for_shell(EarlyInput::Paste(text), cx);
        }
        let Some(screen) = &self.screen else {
            return false;
        };
        if screen.is_safe_to_paste(&text) {
            self.paste_unasked(&text, cx);
        } else {
            cx.emit(TerminalPaneEvent::UnsafePaste(text));
        }
        true
    }

    /// `false` where no session took it: none has started, or its host is away.
    pub(crate) fn paste_unasked(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let Some(screen) = &mut self.screen else {
            return false;
        };
        let bytes = screen.encode_paste(text);
        screen.scroll(ScrollViewport::Bottom);
        let is_taken = self.send(bytes);
        cx.notify();
        is_taken
    }

    /// Copied files, else text, else images as files of their own. Files all left
    /// out are nothing: a file manager puts a file's name beside it as text.
    pub(super) fn clipboard_text(
        &self,
        source: InputSource,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let item = cx.read_from_clipboard();
        let files: Vec<PathBuf> = item
            .iter()
            .flat_map(|item| item.entries())
            .filter_map(|entry| match entry {
                ClipboardEntry::ExternalPaths(files) => Some(files.paths()),
                _ => None,
            })
            .flatten()
            .cloned()
            .collect();
        if !files.is_empty() {
            return self.copied_files_text(&files, source, cx);
        }
        let text = item.as_ref().and_then(ClipboardItem::text);
        let is_text_to_paste = text.as_deref().is_some_and(|text| !is_blank(text));
        if is_text_to_paste || !self.takes_a_paste(cx) {
            return text;
        }
        let Some(copied) = copied_images(item.as_ref()) else {
            return text;
        };
        match source {
            InputSource::User => {
                let Some(pasted) = pasted_images::save(copied, cx) else {
                    return text;
                };
                let words = self.copied_files_text(&pasted.files, source, cx);
                if words.is_none() {
                    pasted_images::discard(&pasted, cx);
                }
                words
            }
            InputSource::Helper => match pasted_images::already_saved(&copied, cx) {
                Some(files) => self.copied_files_text(&files, source, cx),
                None => text,
            },
        }
    }
}

/// Whether there was any text to copy.
pub(super) fn copy(text: Option<String>, cx: &mut Context<TerminalPane>) -> bool {
    let Some(text) = text.filter(|text| !text.is_empty()) else {
        return false;
    };
    copy_text(text, cx);
    true
}

/// A Mac's text view writes U+FFFC as the text of a selection that is only an
/// attachment, such as an image.
fn is_blank(text: &str) -> bool {
    const ATTACHMENT: char = '\u{FFFC}';
    text.chars()
        .all(|it| it.is_whitespace() || it == ATTACHMENT)
}
