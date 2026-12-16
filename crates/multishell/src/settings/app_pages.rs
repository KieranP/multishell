//! The All Projects pages: what every project follows unless it overrides it.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyElement, App, Context, FontFeatures, SharedString, Window, prelude::*, px};
use multishell_core::integrations::shells::{
    CUSTOM_SHELL_ID, LOGIN_SHELL_ID, login_shell_path, trimmed_custom_path,
};
use multishell_core::model::port_block;
use multishell_core::model::settings::{
    Appearance as SavedAppearance, DiffAlgorithm, GitStatusIndicator, NotificationPreference,
};
use multishell_core::model::workspace::Workspace;
use multishell_core::shared::agents::{AGENTS, CUSTOM_ID, agent, effective_id};
use multishell_core::shared::editors::{self, EDITORS};
use multishell_core::shared::session_state::SessionState;
use multishell_daemon::{HostAgents, HostShells};

use super::colors::SettingsColors;
use super::controls::{glyph_slot, number_field, path_text, symbol_button, text_button};
use super::fonts::{SuitedFamilies, find_fonts, font_options, known_fonts};
use super::form::{FormRow, ROW_TEXT_SIZE, group, labeled};
use super::host_tools::{find_shells, known_shells};
use super::location::SettingsSection;
use super::shortcuts;
use super::window::{ChoiceWrite, FieldShape, FieldSpec, SettingsView, write_store};
use crate::agent_launch::{find_agents, known_agents};
use crate::appearance::Appearance;
use crate::components::context_menu::ContextMenuItem;
use crate::components::screen_reader::read_text;
use crate::components::slider::{SliderColors, slider};
use crate::editor_detection::{EditorDetection, find_editors, known_editors};
use crate::hosts::Hosts;
use crate::icons::Icon;
use crate::menus::keys_in_parentheses;
use crate::metrics::Metrics;
use crate::notifications::SHORTEST_NOTIFIED_SECONDS;
use crate::notifications::permission::{
    ask_permission_if_turned_on, known_permission, permission_caption,
};
use crate::theme::{every_theme, open_themes_folder, reload_user_themes, theme_or_default};
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees::display_name;

const POINTS_WIDTH: f32 = 40.0;

/// The page's groups for `section`, top to bottom.
pub(super) fn groups(
    view: &mut SettingsView,
    section: SettingsSection,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let Some(workspace) = saved_workspace(cx).cloned() else {
        return Vec::new();
    };
    match section {
        SettingsSection::General => general(view, &workspace, colors, window, cx),
        SettingsSection::WorktreesNew => new_worktrees(view, &workspace, colors, window, cx),
        SettingsSection::WorktreesExisting => existing_worktrees(view, &workspace, colors, cx),
        SettingsSection::Terminal => terminal(view, &workspace, colors, window, cx),
        SettingsSection::AgentSettings => agent_settings(view, &workspace, colors, window, cx),
        SettingsSection::AgentHooks => super::agent_hooks::groups(view, colors, cx),
        SettingsSection::Notifications => notifications(view, &workspace, colors, cx),
        SettingsSection::Appearance => appearance(view, &workspace, colors, cx),
        SettingsSection::ShortcutsFile
        | SettingsSection::ShortcutsEdit
        | SettingsSection::ShortcutsView
        | SettingsSection::ShortcutsTerminal => shortcuts::groups(view, section, colors, cx),
        _ => Vec::new(),
    }
}

fn titled(title: String, rows: Vec<FormRow>, colors: SettingsColors) -> AnyElement {
    group(Some(title.into()), rows, colors)
}

fn general(
    view: &mut SettingsView,
    workspace: &Workspace,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let chosen = workspace
        .preferred_editor_id
        .clone()
        .filter(|it| it != editors::NONE_ID);
    let options = editor_options(chosen.as_deref(), &known_editors(cx));
    let title = options
        .iter()
        .find(|(_, id)| *id == chosen)
        .map(|(label, _)| label.clone())
        .unwrap_or_default();
    let items = view.choices(
        options,
        &chosen,
        Rc::new(|id: Option<String>, cx: &mut App| {
            write_store(|store| store.set_preferred_editor(id.as_deref()), cx);
        }),
        colors,
        cx,
    );
    let pop_up = view.pop_up(
        "general-editor",
        t!("general-editor"),
        title,
        true,
        items,
        colors,
        cx,
    );
    let refresh = symbol_button(
        "general-editor-refresh",
        Icon::Refresh,
        t!("action-refresh"),
        colors,
    )
    .on_click(|_, _, cx| {
        if let Some(local) = Hosts::client(None, cx) {
            find_editors(&local, cx);
        }
    })
    .into_any_element();
    let editor_info = t!(
        "general-editor-info",
        keys = keys_in_parentheses(
            multishell_core::model::settings::ShortcutCommand::OpenInEditor,
            &workspace.shortcut_overrides,
        )
    );
    let mut editor_rows = vec![labeled(
        "general-editor",
        t!("general-editor"),
        Some(editor_info.into()),
        vec![pop_up, refresh],
        colors,
    )];
    if chosen.as_deref() == Some(editors::CUSTOM_ID) {
        editor_rows.push(
            view.field_row(
                "general-editor-command",
                t!("label-command"),
                Some(t!("general-editor-command-info")),
                FieldSpec::new(
                    |cx| saved(cx, |it| it.custom_editor_command.clone()),
                    |text, cx| write_store(|store| store.set_custom_editor_command(text), cx),
                )
                .placeholder(t!("general-editor-command-prompt"))
                .monospaced(),
                window,
                cx,
            ),
        );
    }
    let shows_ignored = workspace.shows_ignored_files;
    let hidden_files = view.switch_row(
        "general-show-hidden-files",
        t!("general-show-hidden-files"),
        Some(t!("general-show-hidden-files-info")),
        shows_ignored,
        true,
        |is_on, cx| write_store(|store| store.set_shows_ignored_files(is_on), cx),
        colors,
    );
    let state_file = crate::app::state_paths().map(|it| it.state_file());
    let shown_path = state_file
        .as_deref()
        .map(|path| crate::workspace::abbreviated_path(path, std::env::home_dir().as_deref()))
        .unwrap_or_default();
    let mut storage_controls = vec![path_text(shown_path.into(), colors)];
    if let Some(path) = state_file {
        storage_controls.push(
            symbol_button(
                "general-reveal-state-file",
                Icon::MagnifyingGlass,
                crate::platform::reveal_in_file_browser_label(),
                colors,
            )
            .on_click(move |_, _, cx| crate::platform::reveal_in_file_browser(&path, cx))
            .into_any_element(),
        );
    }
    vec![
        titled(t!("general-section-editor"), editor_rows, colors),
        titled(
            t!("general-section-files-panel"),
            vec![hidden_files],
            colors,
        ),
        titled(
            t!("general-section-storage"),
            vec![labeled(
                "general-state-file",
                t!("general-state-file"),
                Some(t!("general-state-file-info").into()),
                storage_controls,
                colors,
            )],
            colors,
        ),
    ]
}

/// The editor pop-up: none, what this machine has in catalogue order, the
/// chosen editor marked where it lacks it, an id this build does not know,
/// then the custom command. A chosen id left out would draw a blank title.
fn editor_options(
    chosen: Option<&str>,
    detection: &EditorDetection,
) -> Vec<(String, Option<String>)> {
    let mut options = vec![(t!("option-none"), None)];
    options.extend(installed_or_chosen_options(
        EDITORS.iter().map(|it| (it.id, it.name)),
        chosen.filter(|it| *it != editors::CUSTOM_ID),
        |id| detection.is_installed(id),
        |name| t!("option-not-installed", name = name),
    ));
    options.push((
        t!("option-custom-command-item"),
        Some(editors::CUSTOM_ID.to_owned()),
    ));
    options
}

/// What is installed of `catalogue`'s ids and names, in its order, and the
/// chosen one where it is not, labelled by `missing_label`; one the catalogue
/// does not know comes last.
fn installed_or_chosen_options(
    catalogue: impl Iterator<Item = (&'static str, &'static str)>,
    chosen: Option<&str>,
    is_installed: impl Fn(&str) -> bool,
    missing_label: impl Fn(&str) -> String,
) -> Vec<(String, Option<String>)> {
    let mut options = Vec::new();
    let mut unknown = chosen;
    for (id, name) in catalogue {
        let is_chosen = chosen == Some(id);
        unknown = unknown.filter(|_| !is_chosen);
        let label = match is_installed(id) {
            true => name.to_owned(),
            false if is_chosen => missing_label(name),
            false => continue,
        };
        options.push((label, Some(id.to_owned())));
    }
    options.extend(unknown.map(|id| (missing_label(id), Some(id.to_owned()))));
    options
}

fn saved<T: Default>(cx: &App, read: impl FnOnce(&Workspace) -> T) -> T {
    saved_workspace(cx).map(read).unwrap_or_default()
}

/// A whole number typed in a field, written once it reads as one.
fn number_spec(read: fn(&Workspace) -> i64, write: fn(i64, &mut App)) -> FieldSpec {
    FieldSpec::new(
        move |cx| saved(cx, |it| read(it).to_string()),
        move |text, cx| {
            if let Ok(number) = text.trim().parse::<i64>() {
                write(number, cx);
            }
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn number_row(
    view: &mut SettingsView,
    id: &'static str,
    label: String,
    info: String,
    unit: Option<String>,
    spec: FieldSpec,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> FormRow {
    let field = view.field(
        id,
        label.clone(),
        spec.text,
        None,
        FieldShape::OneLineAtRight,
        spec.write,
        window,
        cx,
    );
    labeled(
        id,
        label,
        Some(info.into()),
        vec![number_field(&field, unit.map(SharedString::from), colors)],
        colors,
    )
}

/// "A branch typed as "tabs" is named feature/tabs."
pub(super) fn prefix_example(prefix: &str) -> Option<String> {
    let prefix = prefix.trim();
    if prefix.is_empty() {
        return None;
    }
    let typed = t!("worktrees-example-branch-name");
    Some(t!(
        "worktrees-prefix-example",
        typed = typed.clone(),
        branch = format!("{prefix}{typed}")
    ))
}

fn new_worktrees(
    view: &mut SettingsView,
    workspace: &Workspace,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let path = view.field_row(
        "worktrees-path",
        t!("worktrees-path"),
        Some(t!("worktrees-path-info")),
        FieldSpec::new(
            |cx| saved(cx, |it| it.worktree_defaults.worktree_directory.clone()),
            |text, cx| {
                let mut defaults = saved(cx, |it| it.worktree_defaults.clone());
                defaults.worktree_directory = text.to_owned();
                write_store(|store| store.set_worktree_defaults(defaults), cx);
            },
        ),
        window,
        cx,
    );
    let prefix = view.field_row(
        "worktrees-branch-prefix",
        t!("worktrees-branch-prefix"),
        Some(t!("worktrees-branch-prefix-info")),
        FieldSpec::new(
            |cx| saved(cx, |it| it.worktree_defaults.branch_prefix.clone()),
            |text, cx| {
                let mut defaults = saved(cx, |it| it.worktree_defaults.clone());
                defaults.branch_prefix = text.to_owned();
                write_store(|store| store.set_worktree_defaults(defaults), cx);
            },
        )
        .placeholder(t!("worktrees-prefix-none")),
        window,
        cx,
    );
    let example = prefix_example(&workspace.worktree_defaults.branch_prefix)
        .map(|example| FormRow::Caption(example.into()));
    let timeout = number_row(
        view,
        "worktrees-hook-timeout",
        t!("worktrees-hook-timeout"),
        t!("worktrees-hook-timeout-info"),
        Some(t!("worktrees-seconds")),
        number_spec(
            |it| it.project_hook_timeout_seconds,
            |seconds, cx| write_store(|store| store.set_project_hook_timeout_seconds(seconds), cx),
        ),
        colors,
        window,
        cx,
    );
    let start = number_row(
        view,
        "worktrees-port-block-start",
        t!("worktrees-port-block-start"),
        t!("worktrees-port-block-start-info"),
        None,
        number_spec(
            |it| it.port_block_start,
            |port, cx| {
                if port_block::STARTS.contains(&port) {
                    write_store(|store| store.set_port_block_start(port), cx);
                }
            },
        ),
        colors,
        window,
        cx,
    );
    let size = number_row(
        view,
        "worktrees-port-block-size",
        t!("worktrees-port-block-size"),
        t!("worktrees-port-block-size-info"),
        Some(t!("worktrees-ports")),
        number_spec(
            |it| it.port_block_size,
            |size, cx| {
                if port_block::SIZES.contains(&size) {
                    write_store(|store| store.set_port_block_size(size), cx);
                }
            },
        ),
        colors,
        window,
        cx,
    );
    let without_ports = worktrees_without_ports_caption(workspace);
    let ports = [start, size]
        .into_iter()
        .chain(without_ports.map(|it| FormRow::Caption(it.into())))
        .collect();
    vec![
        titled(
            t!("worktrees-section-creating"),
            [Some(path), Some(prefix), example, Some(timeout)]
                .into_iter()
                .flatten()
                .collect(),
            colors,
        ),
        titled(t!("worktrees-section-ports"), ports, colors),
    ]
}

/// The worktrees no block was left for; `None` while every one has its ports.
fn worktrees_without_ports_caption(workspace: &Workspace) -> Option<String> {
    let names: Vec<String> = workspace
        .worktrees_without_ports()
        .into_iter()
        .map(|worktree| {
            let name = display_name(workspace, worktree);
            match workspace.project(&worktree.project_id) {
                Some(project) => t!(
                    "worktrees-without-ports-name",
                    worktree = name,
                    project = project.name()
                ),
                None => name,
            }
        })
        .collect();
    (!names.is_empty()).then(|| {
        t!(
            "worktrees-without-ports",
            highest = port_block::HIGHEST_PORT.to_string(),
            names = names.join(", ")
        )
    })
}

fn indicator_title(indicator: GitStatusIndicator) -> String {
    match indicator {
        GitStatusIndicator::StagedAndUnstaged => t!("indicator-staged-unstaged"),
        GitStatusIndicator::StagedOnly => t!("indicator-staged"),
    }
}

fn algorithm_title(algorithm: DiffAlgorithm) -> String {
    match algorithm {
        DiffAlgorithm::Histogram => t!("diff-algorithm-histogram"),
        DiffAlgorithm::Minimal => t!("diff-algorithm-minimal"),
        DiffAlgorithm::Myers => t!("diff-algorithm-myers"),
        DiffAlgorithm::Patience => t!("diff-algorithm-patience"),
    }
}

fn existing_worktrees(
    view: &mut SettingsView,
    workspace: &Workspace,
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let indicator = workspace.git_status_indicator;
    let indicator_items = view.choices(
        GitStatusIndicator::ALL
            .into_iter()
            .map(|it| (indicator_title(it), it))
            .collect(),
        &indicator,
        Rc::new(|it, cx: &mut App| write_store(|store| store.set_git_status_indicator(it), cx)),
        colors,
        cx,
    );
    let algorithm = workspace.diff_algorithm;
    let algorithm_items = view.choices(
        DiffAlgorithm::ALL
            .into_iter()
            .map(|it| (algorithm_title(it), it))
            .collect(),
        &algorithm,
        Rc::new(|it, cx: &mut App| write_store(|store| store.set_diff_algorithm(it), cx)),
        colors,
        cx,
    );
    let indicator_row = labeled(
        "worktrees-indicator",
        t!("worktrees-indicator"),
        Some(t!("worktrees-indicator-info").into()),
        vec![view.pop_up(
            "worktrees-indicator",
            t!("worktrees-indicator"),
            indicator_title(indicator),
            true,
            indicator_items,
            colors,
            cx,
        )],
        colors,
    );
    let algorithm_row = labeled(
        "worktrees-diff-algorithm",
        t!("worktrees-diff-algorithm"),
        Some(t!("worktrees-diff-algorithm-info").into()),
        vec![view.pop_up(
            "worktrees-diff-algorithm",
            t!("worktrees-diff-algorithm"),
            algorithm_title(algorithm),
            true,
            algorithm_items,
            colors,
            cx,
        )],
        colors,
    );
    let removing = vec![
        view.switch_row(
            "worktrees-confirm-removal",
            t!("worktrees-confirm-removal"),
            Some(t!("worktrees-confirm-removal-info")),
            workspace.confirms_worktree_removal,
            true,
            |is_on, cx| write_store(|store| store.set_confirms_worktree_removal(is_on), cx),
            colors,
        ),
        view.switch_row(
            "worktrees-delete-branch",
            t!("worktrees-delete-branch"),
            Some(t!("worktrees-delete-branch-info")),
            workspace.deletes_branch_with_worktree,
            true,
            |is_on, cx| write_store(|store| store.set_deletes_branch_with_worktree(is_on), cx),
            colors,
        ),
        view.switch_row(
            "worktrees-trash-removed",
            t!("worktrees-trash-removed"),
            Some(t!("worktrees-trash-removed-info")),
            workspace.trashes_removed_worktrees,
            true,
            |is_on, cx| write_store(|store| store.set_trashes_removed_worktrees(is_on), cx),
            colors,
        ),
    ];
    let has_agent = effective_id(workspace.preferred_agent_id.as_deref(), None).is_some();
    let mut updating = vec![view.switch_row(
        "worktrees-send-conflicts",
        t!("worktrees-send-conflicts"),
        Some(t!("worktrees-send-conflicts-info")),
        workspace.sends_conflicts_to_preferred_agent,
        has_agent,
        |is_on, cx| {
            write_store(
                |store| store.set_sends_conflicts_to_preferred_agent(is_on),
                cx,
            )
        },
        colors,
    )];
    if !has_agent {
        updating.push(FormRow::Caption(
            t!("settings-agent-needed-all-projects").into(),
        ));
    }
    vec![
        titled(
            t!("worktrees-section-change-counts"),
            vec![indicator_row, algorithm_row],
            colors,
        ),
        titled(t!("worktrees-section-removing"), removing, colors),
        titled(t!("worktrees-section-updating"), updating, colors),
    ]
}

pub(crate) fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|it| it.is_file() && it.permissions().mode() & 0o111 != 0)
}

/// The Default shell pop-up: the login shell, each found, a saved path no
/// longer found, then a custom path. `None` until the host has answered.
pub(super) fn shell_options(
    chosen: Option<&str>,
    shells: Option<&HostShells>,
) -> Vec<(String, Option<String>)> {
    let login = login_shell(shells);
    let login = match shells.is_some_and(|it| !it.is_login_shell_installed) {
        true => t!("option-login-shell-not-installed", shell = login),
        false => t!("option-login-shell", shell = login),
    };
    let mut options = vec![(login, None)];
    let found = shells.map(|it| it.found.as_slice()).unwrap_or_default();
    for path in found {
        options.push((shell_label(path), Some(path.clone())));
    }
    if let Some(path) = chosen.filter(|it| {
        *it != CUSTOM_SHELL_ID && *it != LOGIN_SHELL_ID && !found.iter().any(|path| path == it)
    }) {
        let label = shell_label(path);
        let label = match shells {
            Some(_) => t!("option-not-installed", name = label),
            None => label,
        };
        options.push((label, Some(path.to_owned())));
    }
    options.push((t!("option-custom-path"), Some(CUSTOM_SHELL_ID.to_owned())));
    options
}

fn login_shell(shells: Option<&HostShells>) -> String {
    shells.map_or_else(
        || login_shell_path().to_owned(),
        |it| it.login_shell.display().to_string(),
    )
}

fn shell_label(path: &str) -> String {
    let name = Path::new(path)
        .file_name()
        .map(|it| it.to_string_lossy().into_owned())
        .unwrap_or_default();
    t!("option-shell-path", name = name, path = path)
}

/// What the custom path's caption says: blank runs the login shell, and a
/// path with nothing executable would fail.
pub(super) fn custom_shell_problem(
    path: &str,
    is_executable: impl Fn(&Path) -> bool,
) -> Option<String> {
    match trimmed_custom_path(path) {
        None => Some(t!("shell-path-blank", shell = login_shell_path())),
        Some(path) if !is_executable(Path::new(path)) => Some(t!("shell-path-not-executable")),
        Some(_) => None,
    }
}

fn terminal(
    view: &mut SettingsView,
    workspace: &Workspace,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let chosen = workspace
        .preferred_shell_id
        .clone()
        .filter(|it| it != LOGIN_SHELL_ID);
    let options = shell_options(chosen.as_deref(), known_shells(None, cx));
    let title = options
        .iter()
        .find(|(_, id)| *id == chosen)
        .map(|(label, _)| label.clone())
        .unwrap_or_default();
    let items = view.choices(
        options,
        &chosen,
        Rc::new(|id: Option<String>, cx: &mut App| {
            write_store(|store| store.set_preferred_shell(id.as_deref()), cx);
        }),
        colors,
        cx,
    );
    let refresh = symbol_button(
        "terminal-refresh-shells",
        Icon::Refresh,
        t!("action-refresh"),
        colors,
    )
    .on_click(|_, _, cx| find_shells(None, cx))
    .into_any_element();
    let mut rows = vec![labeled(
        "terminal-default-shell",
        t!("terminal-default-shell"),
        Some(t!("terminal-default-shell-info").into()),
        vec![
            view.pop_up(
                "terminal-default-shell",
                t!("terminal-default-shell"),
                title,
                true,
                items,
                colors,
                cx,
            ),
            refresh,
        ],
        colors,
    )];
    if chosen.as_deref() == Some(CUSTOM_SHELL_ID) {
        rows.push(
            view.field_row(
                "terminal-path",
                t!("terminal-path"),
                Some(t!("terminal-path-info")),
                FieldSpec::new(
                    |cx| saved(cx, |it| it.custom_shell_path.clone()),
                    |text, cx| write_store(|store| store.set_custom_shell_path(text), cx),
                )
                .placeholder(t!("terminal-path-prompt"))
                .monospaced(),
                window,
                cx,
            ),
        );
        if let Some(problem) = custom_shell_problem(&workspace.custom_shell_path, is_executable) {
            rows.push(FormRow::Caption(problem.into()));
        }
    }
    let first_terminal = vec![
        view.switch_row(
            "terminal-open-on-select",
            t!("terminal-open-on-select"),
            Some(t!("terminal-open-on-select-info")),
            workspace.opens_terminal_on_select,
            true,
            |is_on, cx| write_store(|store| store.set_opens_terminal_on_select(is_on), cx),
            colors,
        ),
        view.switch_row(
            "terminal-open-on-create",
            t!("terminal-open-on-create"),
            Some(t!("terminal-open-on-create-info")),
            workspace.opens_terminal_on_create,
            true,
            |is_on, cx| write_store(|store| store.set_opens_terminal_on_create(is_on), cx),
            colors,
        ),
    ];
    vec![
        titled(t!("terminal-section-new-tabs"), rows, colors),
        titled(
            t!("terminal-section-first-terminal"),
            first_terminal,
            colors,
        ),
    ]
}

/// The Preferred agent pop-up: none, the agents its host has and the chosen
/// one, then the custom command.
pub(super) fn agent_options(
    chosen: Option<&str>,
    agents: Option<&HostAgents>,
) -> Vec<(String, Option<String>)> {
    let mut options = vec![(t!("option-none"), None)];
    options.extend(catalogue_agent_options(
        chosen.filter(|it| *it != CUSTOM_ID),
        agents,
    ));
    options.push((t!("option-custom-command-item"), Some(CUSTOM_ID.to_owned())));
    options
}

/// Rename agent's: the project's agent, then the agents this machine has and
/// the chosen one. A custom command cannot be asked for a name.
fn rename_agent_options(
    chosen: Option<&str>,
    agents: Option<&HostAgents>,
) -> Vec<(String, Option<String>)> {
    let mut options = vec![(t!("option-project-agent"), None)];
    options.extend(catalogue_agent_options(chosen, agents));
    options
}

/// `agents` is `None` until the host has answered, and no agent is called
/// missing before then.
fn catalogue_agent_options(
    chosen: Option<&str>,
    agents: Option<&HostAgents>,
) -> Vec<(String, Option<String>)> {
    installed_or_chosen_options(
        AGENTS.iter().map(|it| (it.id, it.name)),
        chosen,
        |id| agents.is_some_and(|it| it.is_installed(id)),
        |name| match agents {
            Some(_) => t!("option-not-installed", name = name),
            None => name.to_owned(),
        },
    )
}

/// Rename model's: the agent's default, its listed models, and a saved one
/// since dropped from the list, kept as written.
pub(super) fn rename_model_options(
    agent_id: Option<&str>,
    chosen: Option<&str>,
) -> Vec<(String, Option<String>)> {
    let mut options = vec![(t!("option-agent-default-model"), None)];
    let listed = agent_id
        .and_then(agent)
        .map(|it| it.one_shot.models.clone())
        .unwrap_or_default();
    for model in &listed {
        options.push((model.id.to_owned(), Some(model.id.to_owned())));
    }
    if let Some(model) = chosen.filter(|it| !listed.iter().any(|listed| listed.id == *it)) {
        options.push((model.to_owned(), Some(model.to_owned())));
    }
    options
}

/// Rename effort's: the agent's default, then what the model takes, and a
/// saved one it no longer does, kept as written.
fn rename_effort_options(
    agent_id: Option<&str>,
    model: Option<&str>,
    chosen: Option<&str>,
) -> Vec<(String, Option<String>)> {
    let efforts = agent_id
        .and_then(agent)
        .filter(|it| it.one_shot.takes_effort())
        .map(|it| it.one_shot.efforts(model))
        .unwrap_or_default();
    let unlisted = chosen.filter(|it| !efforts.contains(it));
    std::iter::once((t!("option-agent-default-effort"), None))
        .chain(
            efforts
                .iter()
                .copied()
                .chain(unlisted)
                .map(|it| (it.to_owned(), Some(it.to_owned()))),
        )
        .collect()
}

pub(super) fn title_of<T: PartialEq>(options: &[(String, T)], chosen: &T) -> String {
    options
        .iter()
        .find(|(_, value)| value == chosen)
        .map(|(label, _)| label.clone())
        .unwrap_or_default()
}

pub(super) fn refresh_agents(host: Option<&str>, cx: &mut App) {
    if let Some(client) = Hosts::client(host, cx) {
        find_agents(host, &client, cx);
    }
}

/// Where agents are looked up: the login shell's PATH, or why it stood aside.
fn agent_path_info(cx: &App) -> String {
    match known_agents(None, cx) {
        None => t!("agents-path-asking"),
        Some(found) => match &found.fallback_reason {
            Some(reason) => t!("agents-path-fallback", reason = reason.as_str()),
            None => t!(
                "agents-path-from-login-shell",
                shell = found.shell.display().to_string()
            ),
        },
    }
}

fn agent_settings(
    view: &mut SettingsView,
    workspace: &Workspace,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let preferred = effective_id(workspace.preferred_agent_id.as_deref(), None).map(str::to_owned);
    let options = agent_options(preferred.as_deref(), known_agents(None, cx));
    let title = title_of(&options, &preferred);
    let items = view.choices(
        options,
        &preferred,
        Rc::new(|id: Option<String>, cx: &mut App| {
            write_store(|store| store.set_preferred_agent(id.as_deref()), cx);
        }),
        colors,
        cx,
    );
    let refresh = symbol_button(
        "agents-refresh",
        Icon::Refresh,
        t!("action-refresh"),
        colors,
    )
    .on_click(|_, _, cx| refresh_agents(None, cx))
    .into_any_element();
    let path_info = agent_path_info(cx);
    let mut rows = vec![labeled(
        "agents-preferred-agent",
        t!("agents-preferred-agent"),
        Some(path_info.into()),
        vec![
            view.pop_up(
                "agents-preferred-agent",
                t!("agents-preferred-agent"),
                title,
                true,
                items,
                colors,
                cx,
            ),
            refresh,
        ],
        colors,
    )];
    let has_agent = preferred.is_some();
    if preferred.as_deref() == Some(CUSTOM_ID) {
        rows.push(
            view.field_row(
                "agents-command",
                t!("label-command"),
                Some(t!("agents-command-info")),
                FieldSpec::new(
                    |cx| saved(cx, |it| it.custom_agent_command.clone()),
                    |text, cx| write_store(|store| store.set_custom_agent_command(text), cx),
                )
                .placeholder(t!("agents-command-prompt"))
                .monospaced(),
                window,
                cx,
            ),
        );
    } else {
        let flags_id = preferred.clone();
        let read_id = preferred.clone();
        let field_id: &'static str = match preferred.as_deref() {
            Some(id) => agent(id).map_or("agents-flags", |it| flags_field_id(it.id)),
            None => "agents-flags",
        };
        rows.push(
            view.field_row(
                field_id,
                t!("agents-flags"),
                Some(t!("agents-flags-info")),
                FieldSpec::new(
                    move |cx| {
                        let id = read_id.unwrap_or_default();
                        saved(cx, |it| {
                            it.agent_flags.get(&id).cloned().unwrap_or_default()
                        })
                    },
                    move |text, cx| {
                        if let Some(id) = &flags_id {
                            write_store(|store| store.set_agent_flags(text, id), cx);
                        }
                    },
                )
                .placeholder(t!("agents-flags-none"))
                .monospaced()
                .enabled(has_agent),
                window,
                cx,
            ),
        );
    }
    rows.push(view.switch_row(
        "agents-auto-start-tab",
        t!("agents-auto-start-tab"),
        Some(t!(
            "agents-auto-start-tab-info",
            new_tab = keys_in_parentheses(
                multishell_core::model::settings::ShortcutCommand::NewTab,
                &workspace.shortcut_overrides
            ),
            shell_tab = keys_in_parentheses(
                multishell_core::model::settings::ShortcutCommand::NewShellTab,
                &workspace.shortcut_overrides
            )
        )),
        workspace.auto_starts_agent,
        has_agent,
        |is_on, cx| write_store(|store| store.set_auto_starts_agent(is_on), cx),
        colors,
    ));
    rows.push(view.switch_row(
        "agents-auto-start-create",
        t!("agents-auto-start-create"),
        Some(t!("agents-auto-start-create-info")),
        workspace.auto_starts_agent_on_create,
        has_agent,
        |is_on, cx| write_store(|store| store.set_auto_starts_agent_on_create(is_on), cx),
        colors,
    ));
    if !has_agent {
        rows.push(FormRow::Caption(t!("settings-agent-needed-above").into()));
    }
    let rename = auto_rename_rows(view, workspace, colors, cx);
    vec![
        titled(t!("agents-section-preferred"), rows, colors),
        titled(t!("agents-auto-rename"), rename, colors),
    ]
}

/// Each agent's flags field apart, so a change of agent shows its own.
fn flags_field_id(agent_id: &str) -> &'static str {
    AGENTS
        .iter()
        .position(|it| it.id == agent_id)
        .and_then(|index| FLAGS_FIELD_IDS.get(index).copied())
        .unwrap_or("agents-flags")
}

const FLAGS_FIELD_IDS: [&str; 8] = [
    "agents-flags-0",
    "agents-flags-1",
    "agents-flags-2",
    "agents-flags-3",
    "agents-flags-4",
    "agents-flags-5",
    "agents-flags-6",
    "agents-flags-7",
];

fn auto_rename_rows(
    view: &mut SettingsView,
    workspace: &Workspace,
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> Vec<FormRow> {
    let rename_agent = workspace.rename_agent_id.clone();
    let agent_options = rename_agent_options(rename_agent.as_deref(), known_agents(None, cx));
    let agent_title = title_of(&agent_options, &rename_agent);
    let agent_items = view.choices(
        agent_options,
        &rename_agent,
        Rc::new(|id: Option<String>, cx: &mut App| {
            write_store(|store| store.set_rename_agent(id.as_deref()), cx);
        }),
        colors,
        cx,
    );
    let model = workspace.rename_model.clone();
    let model_options = rename_model_options(rename_agent.as_deref(), model.as_deref());
    let model_title = title_of(&model_options, &model);
    let model_items = view.choices(
        model_options,
        &model,
        Rc::new(|model: Option<String>, cx: &mut App| {
            write_store(|store| store.set_rename_model(model.as_deref()), cx);
        }),
        colors,
        cx,
    );
    let effort = workspace.rename_effort.clone();
    let effort_options =
        rename_effort_options(rename_agent.as_deref(), model.as_deref(), effort.as_deref());
    let effort_title = title_of(&effort_options, &effort);
    let effort_items = view.choices(
        effort_options,
        &effort,
        Rc::new(|effort: Option<String>, cx: &mut App| {
            write_store(|store| store.set_rename_effort(effort.as_deref()), cx);
        }),
        colors,
        cx,
    );
    let one_shot = rename_agent
        .as_deref()
        .and_then(agent)
        .map(|it| &it.one_shot);
    let refresh = symbol_button(
        "agents-rename-refresh",
        Icon::Refresh,
        t!("action-refresh"),
        colors,
    )
    .on_click(|_, _, cx| refresh_agents(None, cx))
    .into_any_element();
    vec![
        labeled(
            "agents-rename-agent",
            t!("agents-rename-agent"),
            Some(t!("agents-rename-agent-info").into()),
            vec![
                view.pop_up(
                    "agents-rename-agent",
                    t!("agents-rename-agent"),
                    agent_title,
                    true,
                    agent_items,
                    colors,
                    cx,
                ),
                refresh,
            ],
            colors,
        ),
        labeled(
            "agents-rename-model",
            t!("agents-rename-model"),
            Some(t!("agents-rename-model-info").into()),
            vec![
                view.pop_up(
                    "agents-rename-model",
                    t!("agents-rename-model"),
                    model_title,
                    one_shot.is_some(),
                    model_items,
                    colors,
                    cx,
                ),
                glyph_slot(),
            ],
            colors,
        ),
        labeled(
            "agents-rename-effort",
            t!("agents-rename-effort"),
            Some(t!("agents-rename-effort-info").into()),
            vec![
                view.pop_up(
                    "agents-rename-effort",
                    t!("agents-rename-effort"),
                    effort_title,
                    one_shot.is_some_and(|it| it.takes_effort()),
                    effort_items,
                    colors,
                    cx,
                ),
                glyph_slot(),
            ],
            colors,
        ),
    ]
}

fn notifications(
    view: &mut SettingsView,
    workspace: &Workspace,
    colors: SettingsColors,
    cx: &App,
) -> Vec<AnyElement> {
    let preference = workspace.notification_preference;
    let mut rows = Vec::new();
    for state in NotificationPreference::NOTIFIABLE_STATES {
        let (id, label, info) = match state {
            SessionState::Attention => (
                "notifications-attention",
                t!("state-attention"),
                t!("notifications-attention-info"),
            ),
            SessionState::Failed => (
                "notifications-error",
                t!("state-error"),
                t!(
                    "notifications-error-info",
                    seconds = SHORTEST_NOTIFIED_SECONDS
                ),
            ),
            SessionState::Done | SessionState::Running | SessionState::Idle => (
                "notifications-done",
                t!("state-done"),
                t!(
                    "notifications-done-info",
                    seconds = SHORTEST_NOTIFIED_SECONDS
                ),
            ),
        };
        rows.push(view.switch_row(
            id,
            label,
            Some(info),
            preference.notifies(state),
            true,
            move |is_on, cx| {
                let before = saved(cx, |it| it.notification_preference);
                let mut changed = before;
                changed.set(state, is_on);
                write_store(|store| store.set_notification_preference(changed), cx);
                ask_permission_if_turned_on(before, changed, cx);
            },
            colors,
        ));
    }
    let location = crate::platform::notification_settings_location();
    let caption = permission_caption(known_permission(cx), location.as_deref());
    rows.push(FormRow::Caption(caption.into()));
    vec![titled(t!("notifications-section-states"), rows, colors)]
}

fn slider_colors(colors: SettingsColors) -> SliderColors {
    SliderColors {
        track: colors.switch_off,
        filled: colors.accent,
        knob: gpui::white(),
        knob_edge: colors.control_edge,
        tick: colors.faint_text,
    }
}

#[derive(Clone, Copy)]
pub(super) enum FontUse {
    Terminal,
    File,
    Interface,
}

pub(super) fn write_font(font_use: FontUse, name: Option<&str>, size: f64, cx: &mut App) {
    match font_use {
        FontUse::Terminal => write_store(|store| store.set_terminal_font(name, size), cx),
        FontUse::File => write_store(|store| store.set_file_font(name, size), cx),
        FontUse::Interface => {
            write_store(|store| store.set_ui_font(name, size), cx);
            let family = crate::appearance::chosen_ui_font_family(name, cx);
            let appearance = cx.global_mut::<Appearance>();
            appearance.metrics = Metrics::new(size as f32);
            appearance.ui_font_family = family;
            cx.refresh_windows();
        }
    }
}

fn font_rows(
    view: &mut SettingsView,
    font_use: FontUse,
    saved_font: (Option<String>, f64),
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> Vec<FormRow> {
    let (name, size) = saved_font;
    let (font_id, size_id, font_label, size_label, font_info, size_info, default_label, sizes) =
        match font_use {
            FontUse::Terminal => (
                "appearance-terminal-font",
                "appearance-terminal-size",
                t!("appearance-terminal-font"),
                t!("appearance-terminal-size"),
                t!("appearance-font-info"),
                t!("appearance-terminal-size-info"),
                t!("option-system-monospace"),
                SavedAppearance::TERMINAL_FONT_SIZES,
            ),
            FontUse::File => (
                "appearance-file-font",
                "appearance-file-size",
                t!("appearance-file-font"),
                t!("appearance-file-size"),
                t!("appearance-file-font-info"),
                t!("appearance-file-size-info"),
                t!("option-system-monospace"),
                SavedAppearance::FILE_FONT_SIZES,
            ),
            FontUse::Interface => (
                "appearance-ui-font",
                "appearance-ui-size",
                t!("appearance-ui-font"),
                t!("appearance-ui-size"),
                t!("appearance-ui-font-info"),
                t!("appearance-ui-size-info"),
                t!("option-system-font"),
                SavedAppearance::UI_FONT_SIZES,
            ),
        };
    let suited = match font_use {
        FontUse::Terminal | FontUse::File => SuitedFamilies::Monospaced,
        FontUse::Interface => SuitedFamilies::Proportional,
    };
    let options = font_options(default_label, name.as_deref(), suited, known_fonts(cx));
    let title = options
        .suited
        .iter()
        .chain(&options.others)
        .find(|(_, family)| *family == name)
        .map(|(label, _)| label.clone())
        .unwrap_or_default();
    let write: ChoiceWrite<Option<String>> = Rc::new(move |name, cx| {
        write_font(font_use, name.as_deref(), size, cx);
    });
    let mut items = view.choices(options.suited, &name, write.clone(), colors, cx);
    if !options.others.is_empty() {
        items.push(ContextMenuItem::Separator);
        items.extend(view.choices(options.others, &name, write, colors, cx));
    }
    let refresh = symbol_button(
        SharedString::from(format!("{font_id}-refresh")),
        Icon::Refresh,
        t!("action-refresh"),
        colors,
    )
    .on_click(|_, _, cx| find_fonts(cx))
    .into_any_element();
    let kept_name = name.clone();
    let size_slider = slider(
        size_id,
        size_label.clone(),
        size,
        sizes,
        slider_colors(colors),
        Rc::new(move |size, _, cx| write_font(font_use, kept_name.as_deref(), size, cx)),
    )
    .flex_1()
    .into_any_element();
    let points = read_text(
        "points",
        t!("appearance-points", size = size.round() as i64),
    )
    .flex_none()
    .w(px(POINTS_WIDTH))
    .text_right()
    .font_features(FontFeatures(Arc::new(vec![("tnum".to_owned(), 1)])))
    .text_size(px(ROW_TEXT_SIZE))
    .text_color(colors.text)
    .into_any_element();
    vec![
        labeled(
            font_id,
            font_label.clone(),
            Some(font_info.into()),
            vec![
                view.pop_up(font_id, font_label, title, true, items, colors, cx),
                refresh,
            ],
            colors,
        ),
        labeled(
            size_id,
            size_label,
            Some(size_info.into()),
            vec![size_slider, points],
            colors,
        ),
    ]
}

fn appearance(
    view: &mut SettingsView,
    workspace: &Workspace,
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let themes = every_theme(cx);
    let chosen = workspace.appearance.theme_id.clone();
    let options: Vec<(String, String)> = themes
        .iter()
        .map(|it| (it.name().to_owned(), it.id().to_owned()))
        .collect();
    let title = theme_or_default(&chosen, cx).name().to_owned();
    let items = view.choices(
        options,
        &chosen,
        Rc::new(|id: String, cx: &mut App| {
            crate::window_requests::apply_theme(theme_or_default(&id, cx), cx);
        }),
        colors,
        cx,
    );
    let theme_row = labeled(
        "appearance-theme",
        t!("appearance-theme"),
        Some(t!("appearance-theme-info").into()),
        vec![
            view.pop_up(
                "appearance-theme",
                t!("appearance-theme"),
                title,
                true,
                items,
                colors,
                cx,
            ),
            glyph_slot(),
        ],
        colors,
    );
    let open_folder = text_button(
        "appearance-open-folder",
        t!("appearance-open-folder"),
        false,
        true,
        colors,
    )
    .on_click(|_, _, cx| open_themes_folder(cx))
    .into_any_element();
    let reload = symbol_button(
        "appearance-reload-themes",
        Icon::Refresh,
        t!("appearance-reload-themes"),
        colors,
    )
    .on_click(|_, _, cx| reload_user_themes(cx))
    .into_any_element();
    let files_row = labeled(
        "appearance-theme-files",
        t!("appearance-theme-files"),
        Some(t!("appearance-theme-files-info").into()),
        vec![open_folder, reload],
        colors,
    );
    let saved = &workspace.appearance;
    let terminal = font_rows(
        view,
        FontUse::Terminal,
        (saved.terminal_font_name.clone(), saved.terminal_font_size),
        colors,
        cx,
    );
    let file = font_rows(
        view,
        FontUse::File,
        (saved.file_font_name.clone(), saved.file_font_size),
        colors,
        cx,
    );
    let interface = font_rows(
        view,
        FontUse::Interface,
        (saved.ui_font_name.clone(), saved.ui_font_size),
        colors,
        cx,
    );
    vec![
        titled(
            t!("appearance-section-theme"),
            vec![theme_row, files_row],
            colors,
        ),
        titled(t!("appearance-section-terminal"), terminal, colors),
        titled(t!("appearance-section-file-tabs"), file, colors),
        titled(t!("appearance-section-interface"), interface, colors),
    ]
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::Project;
    use multishell_core::model::worktree::Worktree;

    use super::*;

    fn zsh_only(is_login_shell_installed: bool) -> HostShells {
        HostShells {
            login_shell: "/opt/bin/fish".into(),
            is_login_shell_installed,
            found: vec!["/bin/zsh".to_owned()],
        }
    }

    #[test]
    fn a_saved_shell_no_longer_found_stays_listed_as_not_installed() {
        let options = shell_options(Some("/usr/bin/gone"), Some(&zsh_only(true)));
        let ids: Vec<Option<&str>> = options.iter().map(|(_, id)| id.as_deref()).collect();
        assert_eq!(
            ids,
            [
                None,
                Some("/bin/zsh"),
                Some("/usr/bin/gone"),
                Some(CUSTOM_SHELL_ID)
            ]
        );
        assert_eq!(
            options[2].0,
            t!("option-not-installed", name = shell_label("/usr/bin/gone"))
        );
    }

    #[test]
    fn a_saved_shell_is_not_called_missing_before_the_host_has_answered() {
        let options = shell_options(Some("/usr/bin/fish"), None);
        assert_eq!(options[1].0, shell_label("/usr/bin/fish"));
    }

    #[test]
    fn the_login_shell_is_the_hosts_and_said_to_be_missing_where_it_is_gone() {
        assert_eq!(
            shell_options(None, Some(&zsh_only(true)))[0].0,
            t!("option-login-shell", shell = "/opt/bin/fish")
        );
        assert_eq!(
            shell_options(None, Some(&zsh_only(false)))[0].0,
            t!("option-login-shell-not-installed", shell = "/opt/bin/fish")
        );
    }

    #[test]
    fn a_blank_custom_shell_path_runs_the_login_shell_and_a_missing_one_would_fail() {
        assert!(
            custom_shell_problem("  ", |_| true).is_some_and(|it| it.contains(login_shell_path()))
        );
        assert_eq!(
            custom_shell_problem("/nowhere/nu", |_| false),
            Some(t!("shell-path-not-executable"))
        );
        assert_eq!(custom_shell_problem("/bin/zsh", |_| true), None);
    }

    fn labels(options: &[(String, Option<String>)]) -> Vec<&str> {
        options.iter().map(|(label, _)| label.as_str()).collect()
    }

    #[test]
    fn a_chosen_agent_is_not_called_missing_before_the_host_has_answered() {
        let custom = t!("option-custom-command-item");
        assert_eq!(
            labels(&agent_options(Some("codex"), None)),
            ["None", "Codex", &custom]
        );
        assert_eq!(
            labels(&agent_options(Some("codex"), Some(&HostAgents::default()))),
            ["None", "Codex (not installed)", &custom]
        );
    }

    #[test]
    fn the_agent_list_keeps_a_saved_agent_this_build_does_not_know() {
        let none_installed = HostAgents::default();
        let options = agent_options(Some("future-agent"), Some(&none_installed));
        assert_eq!(options[1].0, "future-agent (not installed)");
        assert_eq!(options[1].1.as_deref(), Some("future-agent"));
    }

    #[test]
    fn a_chosen_custom_command_is_listed_once() {
        let options = agent_options(Some(CUSTOM_ID), Some(&HostAgents::default()));
        assert_eq!(options.len(), 2);
    }

    #[test]
    fn rename_model_lists_the_agents_models_and_keeps_a_saved_one_it_dropped() {
        let options = rename_model_options(Some("claude"), Some("retired-model"));
        let ids: Vec<Option<&str>> = options.iter().map(|(_, id)| id.as_deref()).collect();
        assert_eq!(
            ids,
            [
                None,
                Some("fable"),
                Some("opus"),
                Some("sonnet"),
                Some("haiku"),
                Some("retired-model")
            ]
        );
    }

    #[test]
    fn rename_effort_offers_only_the_default_for_an_agent_with_no_effort_flag() {
        let claude = rename_effort_options(Some("claude"), Some("opus"), None);
        assert!(claude.len() > 1);
        let unknown = rename_effort_options(Some("no-such-agent"), None, None);
        assert_eq!(unknown, [(t!("option-agent-default-effort"), None)]);
    }

    #[test]
    fn the_prefix_example_names_the_branch_with_the_prefix_put_before() {
        let example = prefix_example("kp/ ").unwrap_or_default();
        assert!(example.contains("kp/tabs"), "{example}");
    }

    #[test]
    fn the_worktrees_no_block_was_left_for_are_named_with_their_project() {
        let mut workspace = Workspace::default();
        assert_eq!(worktrees_without_ports_caption(&workspace), None);

        let project = Project::new(Path::new("/repos/acme"));
        for folder in ["/repos/acme", "/trees/login"] {
            let mut worktree =
                Worktree::new(Path::new(folder), project.id().clone(), "abc".to_owned());
            worktree.branch = Some("login".to_owned());
            workspace.worktrees.push(worktree);
        }
        workspace.projects.push(project);
        workspace.port_blocks.insert("/repos/acme".into(), 0);

        let caption = worktrees_without_ports_caption(&workspace).unwrap_or_default();
        assert_eq!(
            caption,
            t!(
                "worktrees-without-ports",
                highest = "65535",
                names = "login (acme)"
            )
        );
    }

    #[test]
    fn a_blank_prefix_has_no_example() {
        assert_eq!(prefix_example(" "), None);
    }

    fn editor_ids(options: &[(String, Option<String>)]) -> Vec<Option<&str>> {
        options.iter().map(|it| it.1.as_deref()).collect()
    }

    #[test]
    fn the_editor_list_holds_none_what_is_installed_and_the_custom_command() {
        let zed_only = EditorDetection::new(&[], |bundle| bundle == "dev.zed.Zed");
        let options = editor_options(None, &zed_only);
        assert_eq!(editor_ids(&options), [None, Some("zed"), Some("custom")]);
        assert_eq!(options[1].0, "Zed");
    }

    #[test]
    fn a_chosen_editor_this_machine_lacks_is_listed_in_catalogue_order_marked() {
        let zed_only = EditorDetection::new(&[], |bundle| bundle == "dev.zed.Zed");
        let options = editor_options(Some("vscode"), &zed_only);
        assert_eq!(
            editor_ids(&options),
            [None, Some("vscode"), Some("zed"), Some("custom")]
        );
        assert_eq!(
            options[1].0,
            t!("option-not-installed", name = "Visual Studio Code")
        );
    }

    #[test]
    fn the_editor_list_keeps_a_saved_editor_this_build_does_not_know() {
        let options = editor_options(Some("future-editor"), &EditorDetection::default());
        assert_eq!(
            editor_ids(&options),
            [None, Some("future-editor"), Some("custom")]
        );
    }
}
