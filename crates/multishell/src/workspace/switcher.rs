//! The quick switcher over the window: opened, moved to a scope and closed,
//! and what its chosen row does. See docs/design/quick-switcher/.

use gpui::{Context, Entity, Focusable, Window, prelude::*};
use multishell_platform::beep;

use super::Workspace;
use crate::detail_cover::shown_cover;
use crate::dialogs::alerts::alert_in_main_window;
use crate::menus::{self, MenuFacts, listed_items};
use crate::quick_switcher::{
    self, QuickSwitcher, QuickSwitcherEvent, SwitcherChoice, SwitcherScope, SwitcherTarget,
};

impl Workspace {
    pub(crate) fn quick_switcher(&self) -> Option<&Entity<QuickSwitcher>> {
        self.quick_switcher.as_ref().map(|(switcher, _)| switcher)
    }

    /// Cmd+P and Shift+Cmd+P: its own key again closes it, the other one
    /// changes its scope.
    pub(super) fn toggle_quick_switcher(
        &mut self,
        scope: SwitcherScope,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        match self.quick_switcher() {
            Some(switcher) if switcher.read(cx).scope() == scope => {
                self.close_quick_switcher(window, cx);
            }
            Some(switcher) => switcher.update(cx, |switcher, cx| switcher.set_scope(scope, cx)),
            None => self.open_quick_switcher(scope, window, cx),
        }
    }

    /// Opened where it is shut, else moved to `scope` where one is given;
    /// `false` under a sheet, which holds the keyboard.
    pub(crate) fn show_quick_switcher(
        &mut self,
        scope: Option<SwitcherScope>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> bool {
        match (self.quick_switcher(), scope) {
            (Some(switcher), Some(scope)) => {
                switcher.update(cx, |switcher, cx| switcher.set_scope(scope, cx));
            }
            (Some(_), None) => {}
            (None, scope) => {
                self.open_quick_switcher(scope.unwrap_or(SwitcherScope::All), window, cx)
            }
        }
        self.quick_switcher.is_some()
    }

    pub(super) fn open_quick_switcher(
        &mut self,
        scope: SwitcherScope,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if self.sheet.is_some() {
            return;
        }
        let panes = self.panes.clone();
        let files_panel = self.files_panel.clone();
        let commands = listed_items(&MenuFacts::of(self, window, cx));
        let switcher =
            cx.new(|cx| QuickSwitcher::new(scope, panes, files_panel, commands, window, cx));
        let events =
            cx.subscribe_in(
                &switcher,
                window,
                |workspace, _, event, window, cx| match event {
                    QuickSwitcherEvent::Closed => workspace.close_quick_switcher(window, cx),
                    QuickSwitcherEvent::LostKeyboard => {
                        workspace.dismiss_quick_switcher(cx);
                    }
                    QuickSwitcherEvent::Chose(target) => {
                        workspace.act_on_switcher_choice(target.clone(), window, cx);
                    }
                },
            );
        window.focus(&switcher.focus_handle(cx), cx);
        self.quick_switcher = Some((switcher, events));
        cx.notify();
    }

    /// Escape, or a click outside it, hands the keyboard back to the pane.
    pub(super) fn close_quick_switcher(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        if self.dismiss_quick_switcher(cx) {
            self.return_keyboard(window, cx);
        }
    }

    /// Takes it down, leaving the keyboard where it is; `false` where it was down.
    pub(super) fn dismiss_quick_switcher(&mut self, cx: &mut Context<Workspace>) -> bool {
        let was_up = self.quick_switcher.take().is_some();
        cx.notify();
        was_up
    }

    /// For a request that turns to a worktree, whose tabs then take the keyboard from it.
    pub(crate) fn yield_quick_switcher(&mut self, cx: &mut Context<Workspace>) {
        if self.dismiss_quick_switcher(cx) {
            self.focused_worktree = None;
        }
    }

    pub(super) fn act_on_switcher_choice(
        &mut self,
        target: SwitcherTarget,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let choice = self.choose_switcher_row(target, window, cx);
        if choice.leads_nowhere() {
            beep(cx);
        }
        let file = match choice {
            SwitcherChoice::OpeningFile(file) => file,
            SwitcherChoice::MenuItem(command) => {
                return cx.defer(move |cx| menus::perform(command, cx));
            }
            SwitcherChoice::FolderRefused(words) => {
                return alert_in_main_window(&words, cx);
            }
            _ => return,
        };
        let worktree = file.worktree.clone();
        let chosen_over = shown_cover(cx);
        let opening = self.open_file(file, window, cx);
        cx.spawn(async move |workspace, cx| {
            if opening.await {
                let _closed = workspace.update(cx, |workspace, cx| {
                    workspace.uncover_chosen_file(&worktree, chosen_over, cx);
                });
            }
        })
        .detach();
    }

    /// A row a request chose: told what the menu would say of an item before the
    /// switcher closes, so a refusal leaves it up.
    pub(crate) fn choose_switcher_row_as_asked(
        &mut self,
        target: SwitcherTarget,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> SwitcherChoice {
        if let SwitcherTarget::Command(path) = &target
            && let Err(refusal) = quick_switcher::chosen_menu_item(path, self, window, cx)
        {
            return refusal;
        }
        self.choose_switcher_row(target, window, cx)
    }

    /// A menu item, a file and a refused folder are left to the caller: a click opens a
    /// PDF in its app, a request refuses it.
    fn choose_switcher_row(
        &mut self,
        target: SwitcherTarget,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> SwitcherChoice {
        self.dismiss_quick_switcher(cx);
        quick_switcher::choose(self, target, window, cx)
    }
}
