//! Files dropped on a pane, or copied and pasted in it: the words its shell or
//! its agent reads them by. See docs/design/terminals/paste-and-drop.md.

use std::path::PathBuf;

use gpui::{Context, ExternalPaths, IntoElement, Window, div, prelude::*};
use multishell_core::integrations::agents::{self, FileMentions, file_path_text};
use multishell_ui::appearance::Appearance;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection};

use super::TerminalPane;
use super::keyboard::InputSource;
use crate::agents::agent_at_prompt;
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
        let session = saved_workspace(cx).and_then(|workspace| workspace.session(self.id));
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
