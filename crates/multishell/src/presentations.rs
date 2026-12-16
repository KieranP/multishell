//! What is up waiting on an answer, which stalls a script that cannot click:
//! `multishell info` lists it, topmost first, and `ui dismiss` takes it down.

use gpui::App;
use serde_json::{Value, json};

use crate::alert_words::AlertWords;
use crate::prompts;
use crate::workspace::workspace_window;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PresentationKind {
    Alert,
    CloseConfirmation,
    WorktreeRemoval,
    ProjectRemoval,
    SharedSettingsTrust,
    BaseUpdate,
    UpdateAbort,
    BranchPublish,
    QuitConfirmation,
    ActionRestart,
    UnsafePaste,
    NewWorktree,
    RemoteProject,
    QuickSwitcher,
    TabRename,
    WorktreeRename,
}

impl PresentationKind {
    /// Read by scripts, so a name never changes.
    fn name(self) -> &'static str {
        match self {
            PresentationKind::Alert => "alert",
            PresentationKind::CloseConfirmation => "close-confirmation",
            PresentationKind::WorktreeRemoval => "worktree-removal",
            PresentationKind::ProjectRemoval => "project-removal",
            PresentationKind::SharedSettingsTrust => "shared-settings-trust",
            PresentationKind::BaseUpdate => "base-update",
            PresentationKind::UpdateAbort => "update-abort",
            PresentationKind::BranchPublish => "branch-publish",
            PresentationKind::QuitConfirmation => "quit-confirmation",
            PresentationKind::ActionRestart => "action-restart",
            PresentationKind::UnsafePaste => "unsafe-paste",
            PresentationKind::NewWorktree => "new-worktree",
            PresentationKind::RemoteProject => "remote-project",
            PresentationKind::QuickSwitcher => "quick-switcher",
            PresentationKind::TabRename => "tab-rename",
            PresentationKind::WorktreeRename => "worktree-rename",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Presentation {
    pub(crate) kind: PresentationKind,
    /// An alert's words, `None` for the rest.
    pub(crate) alert: Option<AlertWords>,
}

impl Presentation {
    fn without_words(kind: PresentationKind) -> Presentation {
        Presentation { kind, alert: None }
    }

    pub(crate) fn json(&self) -> Value {
        match &self.alert {
            None => json!({ "kind": self.kind.name() }),
            Some(AlertWords { title, message }) => json!({
                "kind": self.kind.name(),
                "title": title,
                "message": message,
            }),
        }
    }
}

/// Topmost first: alerts and questions stand over the window's own sheets.
pub(crate) fn presented(cx: &App) -> Vec<Presentation> {
    let in_window = workspace_window(cx)
        .and_then(|window| window.read(cx).ok())
        .map(|workspace| workspace.presentations(cx))
        .unwrap_or_default();
    prompts::raised(cx)
        .map(|(_, presentation)| presentation)
        .chain(in_window.into_iter().map(Presentation::without_words))
        .collect()
}

/// The topmost's Cancel, an alert's OK, or a name field's Escape. Answers what
/// went, `None` where nothing was up.
pub(crate) fn dismiss_topmost(cx: &mut App) -> Option<Presentation> {
    let topmost = prompts::raised(cx).next();
    if let Some((id, presentation)) = topmost {
        prompts::withdraw(id, cx);
        return Some(presentation);
    }
    let dismissed = workspace_window(cx)?.update(cx, |workspace, window, cx| {
        workspace.dismiss_presentation(window, cx)
    });
    dismissed.ok()?.map(Presentation::without_words)
}
