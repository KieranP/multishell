//! A service's page in a window, over a worktree whose pane runs an agent, for the tests of what
//! its Send carries.

use gpui::{App, Context, Window};
use multishell_core::model::worktree::WorktreeId;
use multishell_services::BranchServices;
use multishell_ui::nodes_for_test::SpokenNodes;

use super::samples::put_on_branch_for_test;
use crate::files_panel::PanelPage;
use crate::handoff::handoff_state::miss_on;
use crate::handoff::send_foot::SendOffer;
use crate::handoff::tests::Sending;
use crate::workspace::Workspace;
use crate::workspace_state::change;

type ReadOffer = fn(&WorktreeId, &App) -> SendOffer;

pub(crate) struct SendingPage<T> {
    pub(crate) sending: Sending,
    pub(super) shown: T,
    pub(super) local_tip: String,
    page: PanelPage,
    read_offer: ReadOffer,
}

pub(super) fn worktree() -> WorktreeId {
    WorktreeId::new("/repos/demo")
}

pub(crate) fn to_send(words: &str) -> SendOffer {
    SendOffer::ToSend(Some(words.to_owned()))
}

impl<T> SendingPage<T> {
    pub(super) fn showing(
        page: PanelPage,
        read_offer: ReadOffer,
        sending: Sending,
        shown: T,
        local_tip: &str,
    ) -> SendingPage<T> {
        sending.cx.update(|cx| {
            change(cx, |store| store.set_files_panel_mode(page.mode()));
        });
        SendingPage {
            sending,
            shown,
            local_tip: local_tip.to_owned(),
            page,
            read_offer,
        }
    }

    pub(super) fn hear_branch(&mut self, services: BranchServices) {
        self.hear(|cx| put_on_branch_for_test(&worktree(), "feat", services, cx));
    }

    pub(super) fn hear(&mut self, hear: impl FnOnce(&mut App)) {
        self.sending.cx.update(|cx| {
            hear(cx);
            cx.refresh_windows();
        });
        self.sending.cx.run_until_parked();
    }

    pub(crate) fn in_workspace<R>(
        &mut self,
        act: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> R,
    ) -> R {
        self.sending
            .window
            .update(&mut self.sending.cx, act)
            .unwrap()
    }

    pub(crate) fn offer(&self) -> SendOffer {
        self.sending
            .cx
            .read(|cx| (self.read_offer)(&worktree(), cx))
    }

    pub(crate) fn miss(&self) -> Option<String> {
        self.sending
            .cx
            .read(|cx| miss_on(self.page, &worktree(), cx).map(str::to_owned))
    }

    pub(super) fn spoken(&self) -> SpokenNodes {
        SpokenNodes::of(&mut self.sending.visual())
    }

    /// Whether each box is checked, as a screen reader is told.
    pub(super) fn toggled(&self, label: &str) -> String {
        self.spoken().labelled(label)[0].toggled.clone()
    }

    pub(super) fn until_sent_or_missed(&mut self) {
        let read_offer = self.read_offer;
        self.sending.until(|it| {
            it.cx
                .read(|cx| !matches!(read_offer(&worktree(), cx), SendOffer::Reading(_)))
        });
    }
}
