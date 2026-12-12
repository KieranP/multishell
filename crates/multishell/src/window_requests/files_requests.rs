//! The helper's requests of the Files panel: its rows, filter and folders,
//! its search, its settings, and the menu items that open it.

use gpui::App;
use multishell_core::model::settings::ChangeScope;
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_core::store::WorkspaceStore;
use multishell_daemon::control::{ControlRefusal, ControlReply, control_id};
use multishell_daemon::{Client, TextSearchQuery, WindowAsk};
use serde_json::Value;

use super::{json_reply, main_window, no_window};
use crate::app::menu_action;
use crate::files_panel::{
    FilesPanel, ListedPage, PanelPage, SearchFailure, files_listing, search_listing,
};
use crate::workspace::worktree_in_view;
use crate::workspace_state::{change, saved_workspace};

/// The page the helper reads rows from: refused with no worktree in view,
/// then where the panel is shut or open on Search.
fn listed_page(cx: &App) -> Result<PanelPage, ControlRefusal> {
    if worktree_in_view(cx).is_none() {
        return Err(ControlRefusal::NothingInView {});
    }
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NothingInView {})?;
    let page = PanelPage::of(workspace.files_panel_mode);
    if !workspace.shows_files_panel || page == PanelPage::Search {
        return Err(ControlRefusal::FilesPanelListsNoFiles {});
    }
    Ok(page)
}

/// Runs `act` on the panel, then answers with its rows.
fn with_listing(
    cx: &mut App,
    act: impl FnOnce(
        &mut FilesPanel,
        PanelPage,
        &mut gpui::Context<FilesPanel>,
    ) -> Result<(), ControlRefusal>,
) -> ControlReply {
    let page = match listed_page(cx) {
        Ok(page) => page,
        Err(refusal) => return ControlReply::refused(refusal),
    };
    let Some(handle) = main_window(cx) else {
        return no_window();
    };
    let scope = saved_workspace(cx)
        .map(|it| it.change_scope)
        .unwrap_or_default();
    let listing = handle.update(cx, |workspace, _, cx| {
        workspace.files_panel().clone().update(cx, |panel, cx| {
            act(panel, page, cx)?;
            let rows = panel.rows(page, cx);
            let worktree = panel
                .worktree()
                .map(|it| control_id::worktree(&it.display().to_string()))
                .unwrap_or_default();
            let listed = ListedPage {
                worktree,
                page,
                scope,
                filter: panel.filter(),
                is_reading: panel.is_reading(),
                shown_file: panel.shown_file(),
            };
            Ok(files_listing(listed, &rows))
        })
    });
    match listing {
        Ok(Ok(listing)) => json_reply(&listing),
        Ok(Err(refusal)) => ControlReply::refused(refusal),
        Err(_) => no_window(),
    }
}

pub(super) fn list_files(cx: &mut App) -> ControlReply {
    with_listing(cx, |_, _, _| Ok(()))
}

/// As typed into the panel's field; empty clears it.
pub(super) fn filter_files(text: &str, cx: &mut App) -> ControlReply {
    with_listing(cx, |panel, _, cx| {
        panel.set_filter(text, cx);
        Ok(())
    })
}

/// The folder's chevron, where it is not already that way.
pub(super) fn set_folder_expanded(path: &str, expanded: bool, cx: &mut App) -> ControlReply {
    with_listing(cx, |panel, _, cx| {
        match panel.set_folder_expanded(path, expanded, cx) {
            true => Ok(()),
            false => Err(ControlRefusal::NoFilesFolder {
                path: path.to_owned(),
            }),
        }
    })
}

/// The query set and searched afresh, answered once git has; the panel may
/// be shut, as only git runs.
pub(super) fn search_files(query: TextSearchQuery, ask: WindowAsk, client: Client, cx: &mut App) {
    let refuse = |refusal| client.answer_window_request(ask, ControlReply::refused(refusal));
    let Some(handle) = main_window(cx) else {
        return client.answer_window_request(ask, no_window());
    };
    let waiting = handle.update(cx, |workspace, _, cx| {
        workspace
            .files_panel()
            .update(cx, |panel, cx| panel.search_now(query.clone(), cx))
    });
    let Ok(Some((worktree, waiting))) = waiting else {
        return refuse(ControlRefusal::NothingInView {});
    };
    cx.spawn(async move |_| {
        let reply = match waiting.await {
            Err(_) => ControlReply::refused(ControlRefusal::SearchCancelled {}),
            Ok(Err(SearchFailure::NoGit)) => ControlReply::refused(ControlRefusal::GitNotFound {}),
            Ok(answer) => {
                let worktree = control_id::worktree(&worktree.display().to_string());
                json_reply(&search_listing(worktree, &query, &answer))
            }
        };
        client.answer_window_request(ask, reply);
    })
    .detach();
}

/// As a click on the item would, so a script opens the panel as a person does.
pub(super) fn perform_menu_item(path: &[String], cx: &mut App) -> ControlReply {
    let Some(action) = menu_action(path) else {
        return ControlReply::refused(ControlRefusal::NoMenuItem {
            path: path.join(" > "),
        });
    };
    cx.dispatch_action(action.as_ref());
    ControlReply::done()
}

/// A setting of the Files panel that `config set` writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PanelSetting {
    Mode(FilesPanelMode),
    Scope(ChangeScope),
    ShowsIgnoredFiles(bool),
}

/// `None` for a key that is not the panel's.
pub(super) fn panel_setting(
    key: &str,
    value: &str,
) -> Option<Result<PanelSetting, ControlRefusal>> {
    let setting = match key {
        "filesPanelMode" => FilesPanelMode::from_command_name(value).map(PanelSetting::Mode),
        "changeScope" => serde_json::from_value(Value::String(value.to_owned()))
            .ok()
            .map(PanelSetting::Scope),
        "showsIgnoredFiles" => value.parse().ok().map(PanelSetting::ShowsIgnoredFiles),
        _ => return None,
    };
    Some(setting.ok_or_else(|| ControlRefusal::InvalidValue {
        key: key.to_owned(),
        value: value.to_owned(),
    }))
}

pub(super) fn write_panel_setting(setting: PanelSetting, cx: &mut App) -> ControlReply {
    change(cx, |store: &mut WorkspaceStore| match setting {
        PanelSetting::Mode(mode) => store.set_files_panel_mode(mode),
        PanelSetting::Scope(scope) => store.set_change_scope(scope),
        PanelSetting::ShowsIgnoredFiles(shows) => store.set_shows_ignored_files(shows),
    });
    ControlReply::done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panels_settings_take_the_swift_helpers_words() {
        assert_eq!(
            panel_setting("filesPanelMode", "git"),
            Some(Ok(PanelSetting::Mode(FilesPanelMode::Changes)))
        );
        assert_eq!(
            panel_setting("changeScope", "branch"),
            Some(Ok(PanelSetting::Scope(ChangeScope::Branch)))
        );
        assert_eq!(
            panel_setting("showsIgnoredFiles", "false"),
            Some(Ok(PanelSetting::ShowsIgnoredFiles(false)))
        );
        assert_eq!(
            panel_setting("showsIgnoredFiles", "no"),
            Some(Err(ControlRefusal::InvalidValue {
                key: "showsIgnoredFiles".to_owned(),
                value: "no".to_owned(),
            }))
        );
        assert_eq!(panel_setting("themeID", "nord"), None);
    }
}
