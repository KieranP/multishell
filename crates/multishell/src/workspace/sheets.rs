//! The forms and questions raised over the whole window, one at a time, and
//! what the window has up, topmost first.

use gpui::{App, Context, Entity, EventEmitter, Window, prelude::*};
use multishell_core::model::project::ProjectId;
use multishell_platform::set_close_button_enabled;

use super::{Sheet, Workspace, with_open_workspace};
use crate::dialogs::presentations::PresentationKind;
use crate::dialogs::questions::{QuestionHold, hold_for_sheet, is_question_standing};
use crate::dialogs::title_over;
use crate::projects::RemoteProjectSheet;
use crate::shared_settings::{self, TrustQuestion, TrustSheet, TrustSheetEvent};
use crate::tabs::TabArea;
use crate::terminal::TerminalPane;
use crate::terminal::unsafe_paste_sheet::UnsafePasteSheet;
use crate::worktrees::NewWorktreeSheet;

/// Answered or cancelled, or what it was about has gone.
pub(crate) struct SheetClosed;

impl Workspace {
    pub(super) fn open_new_worktree_sheet(
        &mut self,
        project: Option<ProjectId>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let sheet = cx.new(|cx| NewWorktreeSheet::new(project, window, cx));
        let title = NewWorktreeSheet::title();
        self.raise_until_closed(
            sheet,
            title,
            PresentationKind::NewWorktree,
            None,
            window,
            cx,
        );
    }

    pub(super) fn open_remote_project_sheet(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let sheet = cx.new(|cx| RemoteProjectSheet::new(window, cx));
        let title = RemoteProjectSheet::title();
        self.raise_until_closed(
            sheet,
            title,
            PresentationKind::RemoteProject,
            None,
            window,
            cx,
        );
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
        let Some(held) = self.make_way_for_question(cx) else {
            return;
        };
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
        let Some(held) = self.make_way_for_question(cx) else {
            return;
        };
        let sheet = cx.new(|cx| UnsafePasteSheet::new(text, pane, window, cx));
        let (title, kind) = (UnsafePasteSheet::title(), PresentationKind::UnsafePaste);
        self.raise_until_closed(sheet, title, kind, Some(held), window, cx);
    }

    /// `None` while another question stands, over which a sheet that asks does not go up.
    fn make_way_for_question(&mut self, cx: &mut Context<Workspace>) -> Option<QuestionHold> {
        let held = hold_for_sheet(cx)?;
        self.dismiss_quick_switcher(cx);
        Some(held)
    }

    fn raise_until_closed<V: Render + EventEmitter<SheetClosed>>(
        &mut self,
        sheet: Entity<V>,
        title: String,
        kind: PresentationKind,
        question: Option<QuestionHold>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let closed = cx.subscribe_in(
            &sheet,
            window,
            |workspace, _, _: &SheetClosed, window, cx| {
                workspace.close_sheet(window, cx);
            },
        );
        let sheet = Sheet {
            title,
            view: sheet.into(),
            kind,
            _events: closed,
            _question: question,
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
        let tab_name = self.area_renaming_a_tab(cx).is_some();
        let worktree_name = self.sidebar.read(cx).worktree_being_renamed().is_some();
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
                if let Some(area) = self.area_renaming_a_tab(cx).cloned() {
                    area.update(cx, |area, cx| area.cancel_renaming(window, cx));
                }
            }
            PresentationKind::WorktreeRename => self
                .sidebar
                .update(cx, |sidebar, cx| sidebar.cancel_renaming(cx)),
            _ => self.close_sheet(window, cx),
        }
        Some(topmost)
    }

    fn area_renaming_a_tab(&self, cx: &App) -> Option<&Entity<TabArea>> {
        self.tab_areas
            .values()
            .find(|area| area.read(cx).is_renaming_a_tab())
    }

    pub(crate) fn is_sheet_up(&self) -> bool {
        self.sheet.is_some()
    }

    /// By a sheet, or an alert or question over it.
    pub(crate) fn is_held_by_dialog(&self, window: &Window, cx: &App) -> bool {
        self.is_sheet_up() || title_over(window.window_handle().window_id(), cx).is_some()
    }
}

pub(crate) fn ask_before_pasting(text: String, pane: Entity<TerminalPane>, cx: &mut App) {
    with_open_workspace(cx, |workspace, window, cx| {
        workspace.open_unsafe_paste_sheet(text, &pane, window, cx);
    });
}
