//! Closing a pane or a tab by hand, asked about first where a working agent
//! would end with it, or a review comment being written would be lost.

use gpui::{App, Context, Window};
use multishell_core::model::tabs::TabId;
use multishell_core::shared::id::SessionId;

use super::tab_area::TabArea;
use crate::files::HostsReviewCards;
use crate::questions::{Confirmation, confirm};
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};

#[derive(Clone, Copy)]
pub(super) enum Closing {
    Pane(SessionId),
    Tab(TabId),
}

impl Closing {
    fn title(self) -> String {
        match self {
            Closing::Pane(_) => t!("close-pane-title"),
            Closing::Tab(_) => t!("close-tab-title"),
        }
    }

    fn action(self) -> String {
        match self {
            Closing::Pane(_) => t!("menu-close-pane"),
            Closing::Tab(_) => t!("menu-close-tab"),
        }
    }

    fn confirmation(self) -> Confirmation {
        match self {
            Closing::Pane(id) => Confirmation::ClosePane(id),
            Closing::Tab(id) => Confirmation::CloseTab(id),
        }
    }
}

impl TabArea {
    pub(super) fn close_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<TabArea>) {
        self.request_close(Closing::Tab(id), window, cx);
    }

    pub(super) fn request_close(
        &mut self,
        closing: Closing,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        let sessions = match closing {
            Closing::Pane(pane) => vec![pane],
            Closing::Tab(id) => saved_workspace(cx)
                .and_then(|workspace| workspace.tab(id))
                .map(|tab| tab.session_ids())
                .unwrap_or_default(),
        };
        let message = if self.panes.read(cx).is_agent_working_in(&sessions, cx) {
            t!("dialog-agent-still-working")
        } else if matches!(closing, Closing::Tab(id) if self.holds_review_draft(id, cx)) {
            t!("close-review-draft-message")
        } else {
            return self.close_unasked(closing, window, cx);
        };
        let answer = confirm(
            closing.confirmation(),
            &closing.title(),
            &message,
            &closing.action(),
            window,
            cx,
        );
        cx.spawn_in(window, async move |area, cx| {
            if answer.await {
                let _area_gone = area.update_in(cx, |area, window, cx| {
                    area.close_unasked(closing, window, cx);
                });
            }
        })
        .detach();
    }

    fn holds_review_draft(&self, id: TabId, cx: &App) -> bool {
        let file_tab = self.file_tab(id).map(|view| view.read(cx));
        let all_changes_tab = self.all_changes_tab(id).map(|view| view.read(cx));
        file_tab.is_some_and(|view| view.holds_unsaved_text(cx))
            || all_changes_tab.is_some_and(|view| view.holds_unsaved_text(cx))
    }

    fn close_unasked(&mut self, closing: Closing, window: &mut Window, cx: &mut Context<TabArea>) {
        match closing {
            Closing::Pane(pane) => {
                change(cx, |store| store.close_session(pane));
            }
            Closing::Tab(id) => {
                change(cx, |store| store.close_tab(id));
                self.forget_closed_tab(id);
            }
        }
        self.take_keyboard(window, cx);
    }
}
