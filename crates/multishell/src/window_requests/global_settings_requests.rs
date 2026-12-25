//! The helper's `config global`: every setting by the state file's key, read and written through
//! what the Settings pages call, a value refused where no page would take it.

use std::ops::RangeInclusive;

use gpui::App;
use multishell_core::integrations::agents::{AGENTS, NONE_ID, OneShot, agent, startable_ids};
use multishell_core::integrations::editors;
use multishell_core::integrations::shells::LOGIN_SHELL_ID;
use multishell_core::model::port_block;
use multishell_core::model::settings::{
    KeyCombination, NotifiableState, SavedAppearance, ShortcutCommand, ShortcutOverride,
    WorktreeSettings,
};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::shared::files_panel::FilesPanelMode;
use multishell_core::store::WorkspaceStore;
use multishell_daemon::control::{ControlRefusal, ControlReply};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::json_reply;
use crate::settings::shortcuts::{follow_default, remove_keys, take_keys};
use crate::settings::{
    FontUse, is_font_installed, is_shell_choice, set_state_notifies, write_font,
};
use crate::themes::{apply_theme, known_theme};
use crate::workspace_state::{change, saved_workspace};

const NO_KEYS_WORD: &str = "none";

type Read = Box<dyn Fn(&SavedWorkspace) -> Value>;
/// Whether the value was one the setting takes.
type Write = Box<dyn Fn(&str, &mut App) -> bool>;

struct GlobalSetting {
    key: String,
    read: Read,
    write: Write,
}

pub(super) fn read(key: Option<&str>, cx: &App) -> Result<ControlReply, ControlRefusal> {
    read_global_settings(key, cx).map(|value| json_reply(&value))
}

/// Every setting as an object, or the one `key` names.
fn read_global_settings(key: Option<&str>, cx: &App) -> Result<Value, ControlRefusal> {
    let workspace = saved_workspace(cx).ok_or(ControlRefusal::NoWindow {})?;
    match key {
        Some(key) => Ok((named(key)?.read)(workspace)),
        None => Ok(Value::Object(
            every_setting()
                .into_iter()
                .map(|setting| (setting.key, (setting.read)(workspace)))
                .collect::<Map<String, Value>>(),
        )),
    }
}

pub(crate) fn write_global_setting(
    key: &str,
    value: &str,
    cx: &mut App,
) -> Result<(), ControlRefusal> {
    if (named(key)?.write)(value, cx) {
        return Ok(());
    }
    Err(ControlRefusal::InvalidValue {
        key: key.to_owned(),
        value: value.to_owned(),
    })
}

fn named(key: &str) -> Result<GlobalSetting, ControlRefusal> {
    every_setting()
        .into_iter()
        .find(|setting| setting.key == key)
        .ok_or_else(|| ControlRefusal::NoSetting {
            key: key.to_owned(),
        })
}

fn every_setting() -> Vec<GlobalSetting> {
    let mut settings = appearance_settings();
    settings.extend(agent_settings());
    settings.extend(worktree_settings());
    settings.extend(file_settings());
    settings.extend(terminal_settings());
    settings.extend(editor_settings());
    settings.extend(notification_settings());
    settings.extend(ShortcutCommand::changeable().map(shortcut_setting));
    settings
}

fn setting(
    key: impl Into<String>,
    read: impl Fn(&SavedWorkspace) -> Value + 'static,
    write: impl Fn(&str, &mut App) -> bool + 'static,
) -> GlobalSetting {
    GlobalSetting {
        key: key.into(),
        read: Box::new(read),
        write: Box::new(write),
    }
}

fn flag(
    key: impl Into<String>,
    read: impl Fn(&SavedWorkspace) -> bool + 'static,
    write: impl Fn(&mut WorkspaceStore, bool) + 'static,
) -> GlobalSetting {
    setting(
        key,
        move |workspace| json!(read(workspace)),
        move |text, cx| {
            let Ok(value) = text.parse() else {
                return false;
            };
            change(cx, |store| write(store, value));
            true
        },
    )
}

fn text(
    key: impl Into<String>,
    read: impl Fn(&SavedWorkspace) -> String + 'static,
    write: impl Fn(&mut WorkspaceStore, &str) + 'static,
) -> GlobalSetting {
    setting(
        key,
        move |workspace| json!(read(workspace)),
        move |text, cx| {
            change(cx, |store| write(store, text));
            true
        },
    )
}

/// Empty text is none, which reads back as null.
fn optional_text(
    key: &'static str,
    read: impl Fn(&SavedWorkspace) -> Option<&String> + 'static,
    accepts: impl Fn(&str, &App) -> bool + 'static,
    write: impl Fn(Option<&str>, &mut App) + 'static,
) -> GlobalSetting {
    setting(
        key,
        move |workspace| json!(read(workspace)),
        move |text, cx| {
            let chosen = Some(text).filter(|it| !it.is_empty());
            if !chosen.is_none_or(|it| accepts(it, cx)) {
                return false;
            }
            write(chosen, cx);
            true
        },
    )
}

/// Refused outside `range` rather than clamped, so a write reads back as given.
fn number(
    key: &'static str,
    range: RangeInclusive<i64>,
    read: impl Fn(&SavedWorkspace) -> i64 + 'static,
    write: impl Fn(&mut WorkspaceStore, i64) + 'static,
) -> GlobalSetting {
    setting(
        key,
        move |workspace| json!(read(workspace)),
        move |text, cx| {
            let Some(value) = text.parse().ok().filter(|it| range.contains(it)) else {
                return false;
            };
            change(cx, |store| write(store, value));
            true
        },
    )
}

/// One the state file and the command line both spell as serde does.
fn choice<T: Serialize + DeserializeOwned>(
    key: &'static str,
    read: impl Fn(&SavedWorkspace) -> T + 'static,
    write: impl Fn(&mut WorkspaceStore, T) + 'static,
) -> GlobalSetting {
    setting(
        key,
        move |workspace| json!(read(workspace)),
        move |text, cx| {
            let Ok(value) = serde_json::from_value(json!(text)) else {
                return false;
            };
            change(cx, |store| write(store, value));
            true
        },
    )
}

fn appearance_settings() -> Vec<GlobalSetting> {
    let mut settings = vec![setting(
        "themeID",
        |workspace| json!(workspace.appearance.theme_id),
        |text, cx| {
            let Some(theme) = known_theme(text, cx) else {
                return false;
            };
            apply_theme(theme, cx);
            true
        },
    )];
    settings.extend(font_settings(
        FontUse::Terminal,
        ["fontName", "fontSize"],
        SavedAppearance::TERMINAL_FONT_SIZES,
        |it| (&it.terminal_font_name, it.terminal_font_size),
    ));
    settings.extend(font_settings(
        FontUse::Interface,
        ["uiFontName", "uiFontSize"],
        SavedAppearance::UI_FONT_SIZES,
        |it| (&it.ui_font_name, it.ui_font_size),
    ));
    settings.extend(font_settings(
        FontUse::File,
        ["fileFontName", "fileFontSize"],
        SavedAppearance::FILE_FONT_SIZES,
        |it| (&it.file_font_name, it.file_font_size),
    ));
    settings
}

/// A family installed here, and a size in the whole points its slider steps through.
fn font_settings(
    font_use: FontUse,
    [name_key, size_key]: [&'static str; 2],
    sizes: RangeInclusive<f64>,
    saved: fn(&SavedAppearance) -> (&Option<String>, f64),
) -> [GlobalSetting; 2] {
    let name = optional_text(
        name_key,
        move |workspace| saved(&workspace.appearance).0.as_ref(),
        is_font_installed,
        move |name, cx| {
            if let Some(size) = saved_workspace(cx).map(|it| saved(&it.appearance).1) {
                write_font(font_use, name, size, cx);
            }
        },
    );
    let size = setting(
        size_key,
        move |workspace| json!(saved(&workspace.appearance).1),
        move |text, cx| {
            let size = text
                .parse::<f64>()
                .ok()
                .filter(|it| sizes.contains(it) && it.fract() == 0.0);
            let name = saved_workspace(cx).map(|it| saved(&it.appearance).0.clone());
            let (Some(size), Some(name)) = (size, name) else {
                return false;
            };
            write_font(font_use, name.as_deref(), size, cx);
            true
        },
    );
    [name, size]
}

fn rename_one_shot(cx: &App) -> Option<&'static OneShot> {
    let id = saved_workspace(cx)?.rename_agent_id.as_deref()?;
    agent(id).map(|it| &it.one_shot)
}

fn agent_settings() -> Vec<GlobalSetting> {
    let mut settings = vec![
        optional_text(
            "preferredAgentID",
            |it| it.preferred_agent_id.as_ref(),
            |id, _| id == NONE_ID || startable_ids().any(|it| it == id),
            |id, cx| {
                let own = id.filter(|it| *it != NONE_ID);
                change(cx, |store| store.set_preferred_agent(own));
            },
        ),
        text(
            "customAgentCommand",
            |it| it.custom_agent_command.clone(),
            WorkspaceStore::set_custom_agent_command,
        ),
        flag(
            "autoStartAgent",
            |it| it.auto_starts_agent,
            WorkspaceStore::set_auto_starts_agent,
        ),
        flag(
            "autoStartAgentOnCreate",
            |it| it.auto_starts_agent_on_create,
            WorkspaceStore::set_auto_starts_agent_on_create,
        ),
        optional_text(
            "renameAgentID",
            |it| it.rename_agent_id.as_ref(),
            |id, _| agent(id).is_some(),
            |id, cx| {
                change(cx, |store| store.set_rename_agent(id));
            },
        ),
        optional_text(
            "renameModel",
            |it| it.rename_model.as_ref(),
            |model, cx| rename_one_shot(cx).is_some_and(|it| it.offers_model(model)),
            |model, cx| {
                change(cx, |store| store.set_rename_model(model));
            },
        ),
        optional_text(
            "renameEffort",
            |it| it.rename_effort.as_ref(),
            |effort, cx| {
                let model = saved_workspace(cx).and_then(|it| it.rename_model.as_deref());
                rename_one_shot(cx).is_some_and(|it| it.offers_effort(effort, model))
            },
            |effort, cx| {
                change(cx, |store| store.set_rename_effort(effort));
            },
        ),
    ];
    // The custom command is a whole line of its own, which takes no flags.
    settings.extend(AGENTS.iter().map(|agent| {
        let id = agent.id;
        text(
            format!("agentFlags.{id}"),
            move |it| it.agent_flags.get(id).cloned().unwrap_or_default(),
            move |store, flags| store.set_agent_flags(flags, id),
        )
    }));
    settings
}

fn worktree_default(name: &str, field: fn(&mut WorktreeSettings) -> &mut String) -> GlobalSetting {
    text(
        format!("worktreeDefaults.{name}"),
        move |workspace| field(&mut workspace.worktree_defaults.clone()).clone(),
        move |store, value| {
            let mut defaults = store.workspace().worktree_defaults.clone();
            value.clone_into(field(&mut defaults));
            store.set_worktree_defaults(defaults);
        },
    )
}

fn worktree_settings() -> Vec<GlobalSetting> {
    vec![
        worktree_default("worktreeDirectory", |it| &mut it.worktree_directory),
        worktree_default("branchPrefix", |it| &mut it.branch_prefix),
        choice(
            "worktreeSortOrder",
            |it| it.worktree_sort_order,
            WorkspaceStore::set_worktree_sort_order,
        ),
        flag(
            "showsActiveWorktreesFirst",
            |it| it.shows_active_worktrees_first,
            WorkspaceStore::set_shows_active_worktrees_first,
        ),
        flag(
            "confirmsWorktreeRemoval",
            |it| it.confirms_worktree_removal,
            WorkspaceStore::set_confirms_worktree_removal,
        ),
        flag(
            "deletesBranchWithWorktree",
            |it| it.deletes_branch_with_worktree,
            WorkspaceStore::set_deletes_branch_with_worktree,
        ),
        flag(
            "trashesRemovedWorktrees",
            |it| it.trashes_removed_worktrees,
            WorkspaceStore::set_trashes_removed_worktrees,
        ),
        flag(
            "sendConflictsToPreferredAgent",
            |it| it.sends_conflicts_to_preferred_agent,
            WorkspaceStore::set_sends_conflicts_to_preferred_agent,
        ),
        number(
            "hookTimeoutSeconds",
            0..=i64::MAX,
            |it| it.project_hook_timeout_seconds,
            WorkspaceStore::set_project_hook_timeout_seconds,
        ),
        number(
            "portBlockStart",
            port_block::STARTS,
            |it| it.port_block_start,
            WorkspaceStore::set_port_block_start,
        ),
        number(
            "portBlockSize",
            port_block::SIZES,
            |it| it.port_block_size,
            WorkspaceStore::set_port_block_size,
        ),
        choice(
            "gitStatusIndicator",
            |it| it.git_status_indicator,
            WorkspaceStore::set_git_status_indicator,
        ),
        choice(
            "diffAlgorithm",
            |it| it.diff_algorithm,
            WorkspaceStore::set_diff_algorithm,
        ),
    ]
}

fn file_settings() -> Vec<GlobalSetting> {
    vec![
        choice(
            "fileTabLayout",
            |it| it.file_tab_layout,
            WorkspaceStore::set_file_tab_layout,
        ),
        choice(
            "fileTabRendering",
            |it| it.file_tab_rendering,
            WorkspaceStore::set_file_tab_rendering,
        ),
        // The state file keeps an earlier build's words for the pages.
        setting(
            "filesPanelMode",
            |it| json!(it.files_panel_mode.command_name()),
            |text, cx| {
                let Some(mode) = FilesPanelMode::from_command_name(text) else {
                    return false;
                };
                change(cx, |store| store.set_files_panel_mode(mode));
                true
            },
        ),
        choice(
            "changeScope",
            |it| it.change_scope,
            WorkspaceStore::set_change_scope,
        ),
        flag(
            "showsIgnoredFiles",
            |it| it.shows_ignored_files,
            WorkspaceStore::set_shows_ignored_files,
        ),
    ]
}

fn terminal_settings() -> Vec<GlobalSetting> {
    vec![
        flag(
            "opensTerminalOnSelect",
            |it| it.opens_terminal_on_select,
            WorkspaceStore::set_opens_terminal_on_select,
        ),
        flag(
            "opensTerminalOnCreate",
            |it| it.opens_terminal_on_create,
            WorkspaceStore::set_opens_terminal_on_create,
        ),
        optional_text(
            "defaultShell",
            |it| it.preferred_shell_id.as_ref(),
            |id, _| is_shell_choice(id, false),
            |id, cx| {
                let own = id.filter(|it| *it != LOGIN_SHELL_ID);
                change(cx, |store| store.set_preferred_shell(own));
            },
        ),
        text(
            "customShellPath",
            |it| it.custom_shell_path.clone(),
            WorkspaceStore::set_custom_shell_path,
        ),
    ]
}

fn editor_settings() -> Vec<GlobalSetting> {
    vec![
        optional_text(
            "preferredEditorID",
            |it| it.preferred_editor_id.as_ref(),
            |id, _| {
                [editors::NONE_ID, editors::CUSTOM_ID].contains(&id)
                    || editors::editor(id).is_some()
            },
            |id, cx| {
                let own = id.filter(|it| *it != editors::NONE_ID);
                change(cx, |store| store.set_preferred_editor(own));
            },
        ),
        text(
            "customEditorCommand",
            |it| it.custom_editor_command.clone(),
            WorkspaceStore::set_custom_editor_command,
        ),
    ]
}

/// `notifications.attention`, `.error` and `.done`, as the state file has them.
fn notification_settings() -> impl Iterator<Item = GlobalSetting> {
    NotifiableState::ALL.iter().copied().map(|state| {
        setting(
            format!("notifications.{}", state.word()),
            move |it| json!(it.notification_preference.notifies(state)),
            move |text, cx| {
                let Ok(notifies) = text.parse() else {
                    return false;
                };
                set_state_notifies(state, notifies, cx);
                true
            },
        )
    })
}

/// Keys as the state file spells them or as glyphs, `none`, or blank to
/// follow the default; refused where the page would refuse.
fn shortcut_setting(command: ShortcutCommand) -> GlobalSetting {
    setting(
        format!("shortcuts.{}", command.word()),
        move |workspace| {
            let overrides = &workspace.shortcut_overrides;
            // Blank where another command's change took the default: `none`
            // would be a change of this one's own.
            json!(match overrides.keys(command) {
                Some(keys) => keys.spelled(),
                None if overrides.get(command) == Some(ShortcutOverride::NoKeys) =>
                    NO_KEYS_WORD.to_owned(),
                None => String::new(),
            })
        },
        move |text, cx| {
            let text = text.trim();
            if text.is_empty() {
                follow_default(command, cx);
                return true;
            }
            if text.eq_ignore_ascii_case(NO_KEYS_WORD) {
                remove_keys(command, cx);
                return true;
            }
            KeyCombination::from_spelling(text)
                .or_else(|| KeyCombination::from_glyphs(text))
                .is_some_and(|keys| take_keys(command, keys, cx).is_none())
        },
    )
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use multishell_core::model::settings::{ShortcutOverrides, ShortcutPlatform};
    use multishell_core::store::StateFile;
    use multishell_platform::NotificationPermission::{Allowed, NotAsked};
    use multishell_ui::appearance::{Appearance, set_default_appearance_for_test};
    use multishell_ui::metrics::Metrics;

    use super::*;
    use crate::notifications::permission::fake::FakeDesk;
    use crate::workspace_state::set_store_for_test;

    fn context() -> (tempfile::TempDir, TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let (mut store, _) =
            WorkspaceStore::restored_from(StateFile::new(folder.path().join("state.json")));
        store.set_shortcut_overrides(ShortcutOverrides::on(ShortcutPlatform::Mac));
        let cx = TestAppContext::single();
        cx.update(|cx| {
            set_store_for_test(store, cx);
            set_default_appearance_for_test(cx);
        });
        (folder, cx)
    }

    fn written(key: &str, value: &str, cx: &mut App) -> Value {
        write_global_setting(key, value, cx).unwrap();
        read_global_settings(Some(key), cx).unwrap()
    }

    fn is_refused(key: &str, value: &str, cx: &mut App) -> bool {
        let before = read_global_settings(Some(key), cx).unwrap();
        let refusal = ControlRefusal::InvalidValue {
            key: key.to_owned(),
            value: value.to_owned(),
        };
        write_global_setting(key, value, cx) == Err(refusal)
            && read_global_settings(Some(key), cx).unwrap() == before
    }

    #[test]
    fn each_setting_reads_back_as_it_was_written() {
        let (_folder, cx) = context();
        cx.update(|cx| {
            for (key, value) in [
                ("themeID", "multishell.light"),
                ("preferredAgentID", "codex"),
                ("customAgentCommand", "my-agent --fast"),
                ("agentFlags.claude", "--verbose"),
                ("renameAgentID", "claude"),
                ("worktreeDefaults.worktreeDirectory", "~/trees"),
                ("worktreeDefaults.branchPrefix", "me/"),
                ("worktreeSortOrder", "createdNewestFirst"),
                ("gitStatusIndicator", "stagedOnly"),
                ("diffAlgorithm", "patience"),
                ("fileTabLayout", "split"),
                ("fileTabRendering", "rendered"),
                ("filesPanelMode", "git"),
                ("changeScope", "branch"),
                ("defaultShell", "custom"),
                ("defaultShell", "/bin/sh"),
                ("customShellPath", "/opt/shell"),
                ("preferredEditorID", "custom"),
                ("customEditorCommand", "my-editor"),
                ("shortcuts.split-right", "cmd+backslash"),
            ] {
                assert_eq!(written(key, value, cx), json!(value), "{key}");
            }
            for key in [
                "autoStartAgent",
                "autoStartAgentOnCreate",
                "showsActiveWorktreesFirst",
                "confirmsWorktreeRemoval",
                "deletesBranchWithWorktree",
                "trashesRemovedWorktrees",
                "sendConflictsToPreferredAgent",
                "showsIgnoredFiles",
                "opensTerminalOnSelect",
                "opensTerminalOnCreate",
                "notifications.attention",
                "notifications.error",
                "notifications.done",
            ] {
                for value in [true, false] {
                    assert_eq!(written(key, &value.to_string(), cx), json!(value), "{key}");
                }
            }
            for (key, value) in [
                ("hookTimeoutSeconds", 90),
                ("portBlockStart", 20000),
                ("portBlockSize", 12),
            ] {
                assert_eq!(written(key, &value.to_string(), cx), json!(value), "{key}");
            }
            for key in ["fontSize", "uiFontSize", "fileFontSize"] {
                assert_eq!(written(key, "15", cx), json!(15.0), "{key}");
            }
            assert_eq!(cx.global::<Appearance>().metrics, Metrics::new(15.0));
        });
    }

    #[test]
    fn a_value_no_settings_page_would_take_is_refused_and_changes_nothing() {
        let (_folder, cx) = context();
        cx.update(|cx| {
            for (key, value) in [
                ("themeID", "nope"),
                ("themeID", ""),
                ("fontName", "No Such Font"),
                ("fontSize", "25"),
                ("fontSize", "12.5"),
                ("uiFontSize", "9"),
                ("preferredAgentID", "nobody"),
                ("autoStartAgent", "yes"),
                ("renameAgentID", "custom"),
                ("renameModel", "haiku"),
                ("worktreeSortOrder", "random"),
                ("hookTimeoutSeconds", "-1"),
                ("portBlockStart", "80"),
                ("portBlockSize", "0"),
                ("filesPanelMode", "changes"),
                ("defaultShell", "sh"),
                ("defaultShell", "/no/such/shell"),
                ("preferredEditorID", "nothing"),
                ("shortcuts.split-right", "cmd+t"),
                ("shortcuts.split-right", "cmd+c"),
                ("shortcuts.split-right", "k"),
                ("shortcuts.split-right", "⌘"),
            ] {
                assert!(is_refused(key, value, cx), "{key} {value}");
            }
        });
    }

    #[test]
    fn an_empty_value_clears_a_setting_that_may_be_empty() {
        let (_folder, cx) = context();
        cx.update(|cx| {
            for (key, value) in [
                ("preferredAgentID", "codex"),
                ("defaultShell", "/bin/sh"),
                ("preferredEditorID", "custom"),
            ] {
                written(key, value, cx);
                assert_eq!(written(key, "", cx), Value::Null, "{key}");
            }
            assert_eq!(written("fontName", "", cx), Value::Null);
        });
    }

    #[test]
    fn the_word_for_no_choice_of_ones_own_reads_back_as_null() {
        let (_folder, cx) = context();
        cx.update(|cx| {
            for (key, own, word) in [
                ("preferredAgentID", "codex", "none"),
                ("defaultShell", "/bin/sh", "login"),
                ("preferredEditorID", "custom", "none"),
            ] {
                assert_eq!(written(key, own, cx), json!(own), "{key}");
                assert_eq!(written(key, word, cx), Value::Null, "{key}");
            }
        });
    }

    #[test]
    fn a_notification_turned_on_asks_for_permission_there_and_then() {
        let (_folder, cx) = context();
        let desk = cx.update(|cx| FakeDesk::install(NotAsked, Allowed, cx));

        cx.update(|cx| {
            written("notifications.done", "false", cx);
            assert_eq!(*desk.calls.borrow(), [""; 0]);
            written("notifications.done", "true", cx);
        });

        assert_eq!(*desk.calls.borrow(), ["request"]);
    }

    #[test]
    fn a_shortcut_takes_glyphs_none_and_blank_and_says_where_its_default_was_taken() {
        let (_folder, cx) = context();
        cx.update(|cx| {
            let split_right = "shortcuts.split-right";
            assert_eq!(written(split_right, "⌘\\", cx), json!("cmd+backslash"));
            assert_eq!(written(split_right, "None", cx), json!("none"));
            assert_eq!(written(split_right, " ", cx), json!("cmd+d"));

            written(split_right, "none", cx);
            written("shortcuts.split-down", "cmd+d", cx);
            assert_eq!(written(split_right, "", cx), json!(""));
        });
    }

    #[test]
    fn listing_prints_every_key_and_one_nobody_has_is_refused_by_name() {
        let (_folder, cx) = context();
        cx.update(|cx| {
            let listed = read_global_settings(None, cx).unwrap();

            let keys = listed.as_object().unwrap();
            assert_eq!(keys.len(), every_setting().len());
            assert_eq!(keys["fontName"], Value::Null);
            assert!(keys.contains_key("shortcuts.split-right"));
            assert!(!keys.contains_key("shortcuts.copy"));
            let unknown = ControlRefusal::NoSetting {
                key: "shortcuts.copy".to_owned(),
            };
            assert_eq!(
                read_global_settings(Some("shortcuts.copy"), cx),
                Err(unknown.clone())
            );
            assert_eq!(
                write_global_setting("shortcuts.copy", "none", cx),
                Err(unknown)
            );
        });
    }
}
