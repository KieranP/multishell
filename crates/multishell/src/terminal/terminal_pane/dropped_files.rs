//! Files dropped on a pane, or copied and pasted in it: the words its shell or
//! its agent reads them by. See Docs/design/terminals/paste-and-drop.md.

use std::path::PathBuf;

use gpui::{
    ClipboardEntry, ClipboardItem, Context, ExternalPaths, IntoElement, Window, div, prelude::*,
};
use multishell_core::shared::{agents, id};

use super::TerminalPane;
use super::keyboard::InputSource;
use crate::agents::agent_at_prompt;
use crate::appearance::Appearance;
use crate::platform::copied_images::copied_images;
use crate::terminal::file_path_text::{FileMentions, file_path_text};
use crate::terminal::pasted_images;
use crate::theme::{InterfaceColorKey, InterfaceSection};
use crate::workspace_state::saved_workspace;

impl TerminalPane {
    /// Over the whole pane and bordered while files are dragged over it;
    /// `None` until a shell runs to take them.
    pub(super) fn file_drop_target(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.has_shell() {
            return None;
        }
        let theme = cx.global::<Appearance>().theme;
        let highlight =
            theme.interface_color(InterfaceColorKey::Selection, InterfaceSection::TerminalTab);
        let target = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .drag_over::<ExternalPaths>(move |target, _, _, _| {
                target.border_2().border_color(highlight)
            })
            .on_drop(cx.listener(|pane, files: &ExternalPaths, window, cx| {
                pane.take_dropped_files(files.paths(), window, cx);
            }));
        Some(target)
    }

    /// The space after them leaves the prompt ready for the next word.
    fn take_dropped_files(
        &mut self,
        files: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = file_path_text(files, self.file_mentions(cx).as_ref());
        if self.paste(text.map(|text| text + " "), cx) {
            window.focus(&self.focus_handle, cx);
        }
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
        if is_text_to_paste || !self.has_shell() {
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

    pub(super) fn copied_files_text(
        &self,
        files: &[PathBuf],
        source: InputSource,
        cx: &Context<Self>,
    ) -> Option<String> {
        let mentions = match source {
            InputSource::User => self.file_mentions(cx),
            InputSource::Helper => None,
        };
        file_path_text(files, mentions.as_ref())
    }

    /// `None` at a shell's prompt, or that of an agent that reads no mentions.
    fn file_mentions(&self, cx: &Context<Self>) -> Option<FileMentions> {
        let session = saved_workspace(cx)
            .and_then(|workspace| workspace.session(id::SessionId::from_uuid(self.id)));
        let agent = agent_at_prompt(Some(&self.summary), session)?;
        let prefix = agents::agent(agent)?.file_mention_prefix?;
        // A folder on another host holds none of this machine's files.
        let relative_to = self.home.host.is_none().then(|| {
            let directory = self.agent_directory.as_ref();
            directory.unwrap_or(&self.home.directory).clone()
        });
        Some(FileMentions {
            prefix,
            relative_to,
        })
    }
}

/// A Mac's text view writes U+FFFC as the text of a selection that is only an
/// attachment, such as an image.
fn is_blank(text: &str) -> bool {
    const ATTACHMENT: char = '\u{FFFC}';
    text.chars()
        .all(|it| it.is_whitespace() || it == ATTACHMENT)
}
