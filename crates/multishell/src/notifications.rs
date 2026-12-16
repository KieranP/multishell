//! The system's banners for a pane or worktree that wants the user, and the
//! count on the Dock icon. See Docs/design/agents/board-and-pane-rows.md.

mod log;
pub(crate) mod permission;
mod policy;
mod subject;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::time::SystemTime;

use gpui::{App, Global};
use multishell_core::model::tabs::TabRef;
use multishell_core::shared::id::SessionId;
use multishell_daemon::{SessionState, SessionSummary, StateNews};
use serde_json::Value;

use crate::agents;
use crate::platform::{Banner, dismiss_banner, init_banners, show_banner};
use crate::tabs::pane_title;
use crate::window_requests::MainWindow;
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees::{display_name, shown_creation, stage_of};
use log::{NotificationLog, PostedBanner};
pub(crate) use permission::{NotificationPermission, PermissionAnswer, PermissionDesk};
pub(crate) use policy::SHORTEST_NOTIFIED_SECONDS;
use policy::{notification_body, notification_title, should_notify};
use subject::NotificationSubject;

#[derive(Default)]
struct Notifications {
    log: NotificationLog,
    /// Each subject with a banner up, and the state it said.
    up: HashMap<NotificationSubject, SessionState>,
    is_window_looked_at: bool,
    badge: usize,
}

impl Global for Notifications {}

/// A click on a banner brings its pane or worktree up.
pub(crate) fn init(cx: &mut App) {
    cx.set_global(Notifications::default());
    permission::install_permission_desk(Rc::new(crate::platform::SystemPermissionDesk), cx);
    init_banners(
        |tag, cx| {
            if let Some(subject) = NotificationSubject::from_tag(tag) {
                reveal(&subject, cx);
            }
        },
        cx,
    );
}

/// A banner the last run left describes an agent its quit ended. Tags are
/// sessions' and worktrees' ids, which outlive a run, so every saved one is tried.
pub(crate) fn withdraw_last_runs(cx: &mut App) {
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    let panes = workspace
        .sessions
        .iter()
        .map(|it| NotificationSubject::Pane(it.id));
    let worktrees = workspace
        .worktrees
        .iter()
        .map(|it| NotificationSubject::Worktree(it.id().clone()));
    let tags: Vec<String> = panes.chain(worktrees).map(|it| it.tag()).collect();
    for tag in tags {
        dismiss_banner(&tag, cx);
    }
}

/// The window is in front and shown: a pane in view there needs no banner.
pub(crate) fn set_window_looked_at(is_looked_at: bool, cx: &mut App) {
    cx.default_global::<Notifications>().is_window_looked_at = is_looked_at;
    withdraw_in_view(cx);
}

pub(crate) fn hear_pane_news(
    pane: SessionId,
    news: &StateNews,
    summary: &SessionSummary,
    cx: &mut App,
) {
    let is_on_screen = is_looked_at(cx) && is_pane_in_view(pane, cx);
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    if !should_notify(news, workspace.notification_preference, is_on_screen) {
        return;
    }
    let Some(tab) = workspace.tab_owning(pane) else {
        return;
    };
    let Some((project, worktree)) = place_names(&tab.worktree_id, cx) else {
        return;
    };
    let saved_title = workspace
        .session(pane)
        .map(|session| session.title.as_str());
    let subject = pane_title(tab, saved_title, Some(summary));
    let title = notification_title(&subject, &project, &worktree);
    post(NotificationSubject::Pane(pane), title, news, cx);
}

/// A report naming only a directory, which the worktree's row shows.
pub(crate) fn hear_worktree_news(worktree: &Path, news: &StateNews, cx: &mut App) {
    hear_about_worktree(worktree, None, news, cx);
}

pub(crate) fn hear_auto_rename_failure(worktree: &Path, news: &StateNews, cx: &mut App) {
    let subject = t!("auto-rename-banner-subject");
    hear_about_worktree(worktree, Some(subject), news, cx);
}

/// `subject` leads the banner's title, the worktree's name where `None`.
fn hear_about_worktree(worktree: &Path, subject: Option<String>, news: &StateNews, cx: &mut App) {
    let is_on_screen = is_looked_at(cx) && worktree_with_tabs_drawn(cx) == Some(worktree);
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    if !should_notify(news, workspace.notification_preference, is_on_screen) {
        return;
    }
    let Some((project, name)) = place_names(worktree, cx) else {
        return;
    };
    let title = notification_title(subject.as_ref().unwrap_or(&name), &project, &name);
    post(
        NotificationSubject::Worktree(worktree.to_owned()),
        title,
        news,
        cx,
    );
}

/// What a banner said has stopped being true once its subject's state moves.
pub(crate) fn pane_state_moved(pane: SessionId, state: Option<SessionState>, cx: &mut App) {
    withdraw_if_moved(NotificationSubject::Pane(pane), state, cx);
}

pub(crate) fn worktree_state_moved(worktree: &Path, state: Option<SessionState>, cx: &mut App) {
    withdraw_if_moved(
        NotificationSubject::Worktree(worktree.to_owned()),
        state,
        cx,
    );
}

/// A worktree has one banner, so this takes a directory report's down as well.
pub(crate) fn withdraw_about_worktree(worktree: &Path, cx: &mut App) {
    withdraw(&NotificationSubject::Worktree(worktree.to_owned()), cx);
}

/// Every pane in view, and its worktree, lose their banners once looked at.
pub(crate) fn withdraw_in_view(cx: &mut App) {
    let Some(notifications) = cx.try_global::<Notifications>() else {
        return;
    };
    if notifications.up.is_empty() || !notifications.is_window_looked_at {
        return;
    }
    let Some(worktree) = worktree_with_tabs_drawn(cx).map(Path::to_owned) else {
        return;
    };
    let in_view: Vec<NotificationSubject> = notifications
        .up
        .keys()
        .filter(|subject| match subject {
            NotificationSubject::Pane(pane) => is_pane_in_view(*pane, cx),
            NotificationSubject::Worktree(path) => *path == worktree,
        })
        .cloned()
        .collect();
    for subject in in_view {
        withdraw(&subject, cx);
    }
}

/// A banner about a pane closed, or a worktree gone, has nothing to reveal.
pub(crate) fn withdraw_gone(cx: &mut App) {
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    let gone: Vec<NotificationSubject> = cx
        .try_global::<Notifications>()
        .into_iter()
        .flat_map(|notifications| notifications.up.keys())
        .filter(|subject| match subject {
            NotificationSubject::Pane(pane) => workspace.tab_owning(*pane).is_none(),
            NotificationSubject::Worktree(path) => workspace.worktree(path).is_none(),
        })
        .cloned()
        .collect();
    for subject in gone {
        withdraw(&subject, cx);
    }
}

/// The Dock icon's count: what the board's Waiting column shows, so it
/// follows the board's filter.
pub(crate) fn show_badge_count(count: usize, cx: &mut App) {
    let notifications = cx.default_global::<Notifications>();
    if notifications.badge != count {
        notifications.badge = count;
        crate::platform::show_badge(count, cx);
    }
}

/// What `debug notifications` prints.
pub(crate) fn debug_record(cx: &App) -> Option<Value> {
    let notifications = cx.try_global::<Notifications>()?;
    let up: HashSet<NotificationSubject> = notifications.up.keys().cloned().collect();
    Some(notifications.log.record(&up, notifications.badge))
}

fn post(subject: NotificationSubject, title: String, news: &StateNews, cx: &mut App) {
    let body = notification_body(news);
    let banner = Banner {
        tag: subject.tag().into(),
        title: title.clone().into(),
        body: body.clone().into(),
    };
    show_banner(banner, cx);
    let notifications = cx.default_global::<Notifications>();
    notifications.up.insert(subject.clone(), news.state);
    notifications.log.append(PostedBanner {
        title,
        body,
        subject,
        posted_at: SystemTime::now(),
    });
}

fn withdraw_if_moved(subject: NotificationSubject, state: Option<SessionState>, cx: &mut App) {
    let said = cx
        .try_global::<Notifications>()
        .and_then(|notifications| notifications.up.get(&subject).copied());
    if said.is_some() && said != state {
        withdraw(&subject, cx);
    }
}

fn withdraw(subject: &NotificationSubject, cx: &mut App) {
    if cx
        .default_global::<Notifications>()
        .up
        .remove(subject)
        .is_some()
    {
        dismiss_banner(&subject.tag(), cx);
    }
}

fn is_looked_at(cx: &App) -> bool {
    cx.try_global::<Notifications>()
        .is_some_and(|notifications| notifications.is_window_looked_at)
}

/// The selected worktree where its tabs are drawn: not under the board, nor
/// under a create's or removal's stage.
fn worktree_with_tabs_drawn(cx: &App) -> Option<&Path> {
    if agents::is_board_shown(cx) || shown_creation(cx).is_some() {
        return None;
    }
    let selected = saved_workspace(cx)?.selected_worktree_id.as_deref()?;
    stage_of(selected, cx).is_none().then_some(selected)
}

/// Its tab is one its group shows in the worktree drawn; says nothing of focus.
fn is_pane_in_view(pane: SessionId, cx: &App) -> bool {
    let (Some(worktree), Some(workspace)) = (worktree_with_tabs_drawn(cx), saved_workspace(cx))
    else {
        return false;
    };
    workspace
        .shown_tabs(worktree)
        .iter()
        .any(|tab| matches!(tab, TabRef::Terminal(tab) if tab.root.contains(pane)))
}

/// The project's name and the worktree's, as the sidebar the user pictures says them.
fn place_names(worktree: &Path, cx: &App) -> Option<(String, String)> {
    let workspace = saved_workspace(cx)?;
    let worktree = workspace.worktree(worktree)?;
    let project = workspace
        .project(&worktree.project_id)
        .map(|project| project.name())
        .unwrap_or_default();
    Some((project, display_name(workspace, worktree)))
}

fn reveal(subject: &NotificationSubject, cx: &mut App) {
    let Some(window) = cx.try_global::<MainWindow>().map(|main| main.0) else {
        return;
    };
    let subject = subject.clone();
    let revealed = window.update(cx, |workspace, window, cx| {
        window.activate_window();
        match subject {
            NotificationSubject::Pane(pane) => {
                workspace.show_pane(pane.uuid(), cx);
            }
            NotificationSubject::Worktree(path) => {
                workspace.show_worktree(&path, cx);
            }
        }
    });
    if revealed.is_ok() {
        cx.activate(true);
    }
}
