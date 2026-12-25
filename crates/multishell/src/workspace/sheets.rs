//! The forms and questions raised over the whole window, one at a time, and
//! what the window has up, topmost first.

use gpui::{App, Context, Entity, Window, prelude::*};
use multishell_core::model::project::ProjectId;
use multishell_platform::set_close_button_enabled;

use super::{Sheet, Workspace, workspace_window};
use crate::presentations::PresentationKind;
use crate::projects::{RemoteProjectSheet, RemoteProjectSheetEvent};
use crate::questions::{hold_for_sheet, is_question_standing};
use crate::shared_settings::{self, TrustQuestion, TrustSheet, TrustSheetEvent};
use crate::tabs::TabArea;
use crate::terminal::TerminalPane;
use crate::terminal::unsafe_paste_sheet::{UnsafePasteSheet, UnsafePasteSheetClosed};
use crate::worktrees::{NewWorktreeSheet, NewWorktreeSheetEvent};

impl Workspace {
    pub(super) fn open_new_worktree_sheet(
        &mut self,
        project: Option<ProjectId>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let sheet = cx.new(|cx| NewWorktreeSheet::new(project, window, cx));
        let events = cx.subscribe_in(&sheet, window, |workspace, _, event, window, cx| {
            let NewWorktreeSheetEvent::Closed = event;
            workspace.close_sheet(window, cx);
        });
        let sheet = Sheet {
            title: NewWorktreeSheet::title(),
            view: sheet.into(),
            kind: PresentationKind::NewWorktree,
            _events: events,
            _question: None,
        };
        self.raise_sheet(sheet, window, cx);
    }

    pub(super) fn open_remote_project_sheet(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let sheet = cx.new(|cx| RemoteProjectSheet::new(window, cx));
        let events = cx.subscribe_in(&sheet, window, |workspace, _, event, window, cx| {
            let RemoteProjectSheetEvent::Closed = event;
            workspace.close_sheet(window, cx);
        });
        let sheet = Sheet {
            title: RemoteProjectSheet::title(),
            view: sheet.into(),
            kind: PresentationKind::RemoteProject,
            _events: events,
            _question: None,
        };
        self.raise_sheet(sheet, window, cx);
    }

    /// Withdraws a question whose file has moved on, asking about what it says
    /// now, and raises the one the user turned to a project for.
    pub(super) fn settle_trust_question(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let mut asks_about = shared_settings::take_project_to_ask_about(cx);
        if let Some(question) = self.trust_question_up(cx) {
            let current = shared_settings::trust_question_about(question.project(), cx);
            if current.as_ref() == Some(&question) {
                return;
            }
            self.close_sheet(window, cx);
            asks_about = Some(question.project().clone());
        }
        // Dropped rather than kept for later: the next turn to the project asks.
        if self.sheet.is_some() || is_question_standing(cx) {
            return;
        }
        let question =
            asks_about.and_then(|project| shared_settings::trust_question_about(&project, cx));
        if let Some(question) = question {
            self.open_trust_sheet(question, window, cx);
        }
    }

    pub(super) fn trust_question_up(&self, cx: &App) -> Option<TrustQuestion> {
        let view = self.sheet.as_ref()?.view.clone();
        let sheet = view.downcast::<TrustSheet>().ok()?;
        Some(sheet.read(cx).question().clone())
    }

    fn open_trust_sheet(
        &mut self,
        question: TrustQuestion,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let Some(held) = hold_for_sheet(cx) else {
            return;
        };
        self.dismiss_quick_switcher(cx);
        let sheet = cx.new(|cx| TrustSheet::new(question, window, cx));
        let events = cx.subscribe_in(&sheet, window, |workspace, sheet, event, window, cx| {
            if let TrustSheetEvent::Answered { is_trusted } = event {
                let question = sheet.read(cx).question().clone();
                shared_settings::record_answer(&question, *is_trusted, cx);
            }
            workspace.close_sheet(window, cx);
        });
        let sheet = Sheet {
            title: sheet.read(cx).title(),
            view: sheet.into(),
            kind: PresentationKind::SharedSettingsTrust,
            _events: events,
            _question: Some(held),
        };
        self.raise_sheet(sheet, window, cx);
    }

    /// One at a time: a paste under another sheet is refused.
    fn open_unsafe_paste_sheet(
        &mut self,
        text: String,
        pane: &Entity<TerminalPane>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if self.sheet.is_some() {
            return;
        }
        let Some(held) = hold_for_sheet(cx) else {
            return;
        };
        self.dismiss_quick_switcher(cx);
        let sheet = cx.new(|cx| UnsafePasteSheet::new(text, pane, window, cx));
        let events = cx.subscribe_in(
            &sheet,
            window,
            |workspace, _, _: &UnsafePasteSheetClosed, window, cx| {
                workspace.close_sheet(window, cx);
            },
        );
        let sheet = Sheet {
            title: UnsafePasteSheet::title(),
            view: sheet.into(),
            kind: PresentationKind::UnsafePaste,
            _events: events,
            _question: Some(held),
        };
        self.raise_sheet(sheet, window, cx);
    }

    fn raise_sheet(&mut self, sheet: Sheet, window: &Window, cx: &mut Context<Workspace>) {
        self.sheet = Some(sheet);
        set_close_button_enabled(false, window, cx);
        cx.notify();
    }

    pub(super) fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Workspace>) {
        self.sheet = None;
        set_close_button_enabled(true, window, cx);
        self.return_keyboard(window, cx);
        cx.notify();
    }

    /// What this window itself has up, topmost first.
    pub(crate) fn presentations(&self, cx: &App) -> Vec<PresentationKind> {
        let sheet = self.sheet.as_ref().map(|sheet| sheet.kind);
        let switcher = self.quick_switcher.is_some();
        let tab_name = self.area_naming_a_tab(cx).is_some();
        let worktree_name = self.sidebar.read(cx).worktree_being_named().is_some();
        [
            sheet,
            switcher.then_some(PresentationKind::QuickSwitcher),
            tab_name.then_some(PresentationKind::TabRename),
            worktree_name.then_some(PresentationKind::WorktreeRename),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub(crate) fn sheet_title(&self) -> Option<&str> {
        self.sheet.as_ref().map(|sheet| sheet.title.as_str())
    }

    /// Takes down the topmost of `presentations`, as its Cancel or Escape would.
    pub(crate) fn dismiss_presentation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Option<PresentationKind> {
        let topmost = self.presentations(cx).first().copied()?;
        match topmost {
            PresentationKind::QuickSwitcher => self.close_quick_switcher(window, cx),
            PresentationKind::TabRename => {
                if let Some(area) = self.area_naming_a_tab(cx).cloned() {
                    area.update(cx, |area, cx| area.cancel_renaming(window, cx));
                }
            }
            PresentationKind::WorktreeRename => self
                .sidebar
                .update(cx, |sidebar, cx| sidebar.cancel_naming(cx)),
            _ => self.close_sheet(window, cx),
        }
        Some(topmost)
    }

    fn area_naming_a_tab(&self, cx: &App) -> Option<&Entity<TabArea>> {
        self.tab_areas
            .values()
            .find(|area| area.read(cx).is_renaming_a_tab())
    }

    pub(crate) fn is_sheet_up(&self) -> bool {
        self.sheet.is_some()
    }
}

pub(crate) fn ask_before_pasting(text: String, pane: Entity<TerminalPane>, cx: &mut App) {
    let Some(handle) = workspace_window(cx) else {
        return;
    };
    let _closed = handle.update(cx, |workspace, window, cx| {
        workspace.open_unsafe_paste_sheet(text, &pane, window, cx);
    });
}
