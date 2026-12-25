//! The All Projects pages: what every project follows unless it overrides it.

mod agent_settings;
mod appearance;

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{AnyElement, App, Context, SharedString, Window, prelude::*};
use multishell_core::integrations::agents::{AGENTS, CUSTOM_ID, effective_id};
use multishell_core::integrations::editors::{self, EDITORS};
use multishell_core::integrations::shells::{CUSTOM_SHELL_ID, LOGIN_SHELL_ID, trimmed_custom_path};
use multishell_core::model::port_block;
use multishell_core::model::settings::{
    DiffAlgorithm, GitStatusIndicator, NotifiableState, WorktreeSettings,
};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::store::WorkspaceStore;
use multishell_daemon::{HostAgents, HostShells};
use multishell_subprocess::executable::is_runnable_file;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::{glyph_button, number_field, path_text};
use multishell_ui::components::settings_style::form::{FormRow, group, labelled_row};
use multishell_ui::icons::Icon;

use super::host_tools::{known_shells, refresh_tools};
use super::location::SettingsSection;
use super::shortcuts_page;
use super::window::{ChoiceWrite, FieldShape, FieldSpec, SettingsView, write_store};
use crate::abbreviated_path::abbreviated_path;
use crate::app::home_directory;
use crate::editor_detection::{EditorDetection, known_editors};
use crate::file_actions::reveal_in_file_browser_label;
use crate::menus::keys_in_parentheses;
use crate::notifications::SHORTEST_NOTIFIED_SECONDS;
use crate::notifications::permission::{
    ask_permission_if_turned_on, known_permission, notification_settings_location,
    permission_caption,
};
use crate::words::t;
use crate::workspace_state::saved_workspace;
use crate::worktrees::display_name;

pub(crate) use appearance::{FontUse, write_font};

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
        SettingsSection::AgentSettings => {
            agent_settings::groups(view, &workspace, colors, window, cx)
        }
        SettingsSection::AgentHooks => super::agent_hooks::groups(view, colors, window, cx),
        SettingsSection::Notifications => notifications(view, &workspace, colors, cx),
        SettingsSection::Appearance => appearance::groups(view, &workspace, colors, cx),
        SettingsSection::ShortcutsFile
        | SettingsSection::ShortcutsEdit
        | SettingsSection::ShortcutsView
        | SettingsSection::ShortcutsTerminal => shortcuts_page::groups(view, section, colors, cx),
        _ => Vec::new(),
    }
}

fn titled(title: String, rows: Vec<FormRow>, colors: SettingsColors) -> AnyElement {
    group(Some(title.into()), rows, colors)
}

fn general(
    view: &mut SettingsView,
    workspace: &SavedWorkspace,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let chosen = workspace
        .preferred_editor_id
        .clone()
        .filter(|it| it != editors::NONE_ID);
    let editor_info = t!(
        "general-editor-info",
        keys = keys_in_parentheses(
            multishell_core::model::settings::ShortcutCommand::OpenInEditor,
            &workspace.shortcut_overrides,
        )
    );
    let mut editor_rows = vec![
        FoundChoices {
            id: "general-editor",
            refresh_id: "general-editor-refresh",
            label: t!("general-editor"),
            info: editor_info,
            options: editor_options(chosen.as_deref(), &known_editors(cx)),
            chosen: &chosen,
            write: Rc::new(|id: Option<String>, cx: &mut App| {
                write_store(|store| store.set_preferred_editor(id.as_deref()), cx);
            }),
        }
        .row(view, colors, cx),
    ];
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
        .map(|path| abbreviated_path(path, home_directory().as_deref()))
        .unwrap_or_default();
    let mut storage_controls = vec![path_text(shown_path.into(), colors)];
    if let Some(path) = state_file {
        storage_controls.push(reveal_button("general-reveal-state-file", path, colors));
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
            vec![labelled_row(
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

/// The editor pop-up: none, what this machine has, then the custom command. The chosen id is kept
/// where it is missing or unknown, or the title would be blank.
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

/// What is installed of `catalogue`'s ids and names, in its order, and the chosen one where it is
/// not, labelled by `missing_label`; one the catalogue does not know comes last.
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

fn saved<T: Default>(cx: &App, read: impl FnOnce(&SavedWorkspace) -> T) -> T {
    saved_workspace(cx).map(read).unwrap_or_default()
}

/// A whole number's setting: `write` brings one typed within its limits.
struct NumberSetting {
    read: fn(&SavedWorkspace) -> i64,
    write: fn(&mut WorkspaceStore, i64),
}

impl NumberSetting {
    fn shown(&self, cx: &App) -> String {
        saved(cx, |it| (self.read)(it).to_string())
    }

    /// The saved number stays where `text` is none.
    fn commit(&self, text: &str, cx: &mut App) -> String {
        if let Ok(number) = text.trim().parse::<i64>()
            && number != saved(cx, self.read)
        {
            write_store(|store| (self.write)(store, number), cx);
        }
        self.shown(cx)
    }
}

#[expect(clippy::too_many_arguments, reason = "each is one part of the row")]
fn number_row(
    view: &mut SettingsView,
    id: &'static str,
    label: String,
    info: String,
    unit: Option<String>,
    number: NumberSetting,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> FormRow {
    let field = view.committed_field(
        id,
        label.clone(),
        number.shown(cx),
        String::new(),
        FieldShape::OneLineAtRight,
        Rc::new(move |text, cx| number.commit(text, cx)),
        window,
        cx,
    );
    labelled_row(
        id,
        label,
        Some(info.into()),
        vec![number_field(&field, unit.map(SharedString::from), colors)],
        colors,
    )
}

/// "A branch typed as "tabs" is named feature/tabs."
fn prefix_example(prefix: &str) -> Option<String> {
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

fn change_worktree_defaults(change: impl FnOnce(&mut WorktreeSettings), cx: &mut App) {
    let mut defaults = saved(cx, |it| it.worktree_defaults.clone());
    change(&mut defaults);
    write_store(|store| store.set_worktree_defaults(defaults), cx);
}

fn new_worktrees(
    view: &mut SettingsView,
    workspace: &SavedWorkspace,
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
            |text, cx| change_worktree_defaults(|it| it.worktree_directory = text.to_owned(), cx),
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
            |text, cx| change_worktree_defaults(|it| it.branch_prefix = text.to_owned(), cx),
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
        NumberSetting {
            read: |it| it.project_hook_timeout_seconds,
            write: WorkspaceStore::set_project_hook_timeout_seconds,
        },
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
        NumberSetting {
            read: |it| it.port_block_start,
            write: WorkspaceStore::set_port_block_start,
        },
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
        NumberSetting {
            read: |it| it.port_block_size,
            write: WorkspaceStore::set_port_block_size,
        },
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
fn worktrees_without_ports_caption(workspace: &SavedWorkspace) -> Option<String> {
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
            names = listed_in_a_sentence(&names)
        )
    })
}

fn listed_in_a_sentence(names: &[String]) -> String {
    match names {
        [first, last] => t!(
            "worktrees-without-ports-two",
            first = first.as_str(),
            last = last.as_str()
        ),
        [others @ .., last] if !others.is_empty() => t!(
            "worktrees-without-ports-many",
            names = others.join(", "),
            last = last.as_str()
        ),
        _ => names.concat(),
    }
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
    workspace: &SavedWorkspace,
    colors: SettingsColors,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let indicator_row = pop_up_row(
        view,
        "worktrees-indicator",
        t!("worktrees-indicator"),
        t!("worktrees-indicator-info"),
        GitStatusIndicator::ALL
            .iter()
            .map(|&it| (indicator_title(it), it))
            .collect(),
        &workspace.git_status_indicator,
        Rc::new(|it, cx| write_store(|store| store.set_git_status_indicator(it), cx)),
        None,
        colors,
        cx,
    );
    let algorithm_row = pop_up_row(
        view,
        "worktrees-diff-algorithm",
        t!("worktrees-diff-algorithm"),
        t!("worktrees-diff-algorithm-info"),
        DiffAlgorithm::ALL
            .iter()
            .map(|&it| (algorithm_title(it), it))
            .collect(),
        &workspace.diff_algorithm,
        Rc::new(|it, cx| write_store(|store| store.set_diff_algorithm(it), cx)),
        None,
        colors,
        cx,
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

/// This machine's stands in until the host has answered.
fn login_shell(shells: Option<&HostShells>) -> String {
    let shell = shells.map_or_else(multishell_subprocess::login_shell::own_login_shell, |it| {
        it.login_shell.clone()
    });
    shell.display().to_string()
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
fn custom_shell_problem(
    path: &str,
    login_shell: &str,
    is_runnable: impl Fn(&Path) -> bool,
) -> Option<String> {
    match trimmed_custom_path(path) {
        None => Some(t!("shell-path-blank", shell = login_shell)),
        Some(path) if !is_runnable(Path::new(path)) => Some(t!("shell-path-not-executable")),
        Some(_) => None,
    }
}

fn terminal(
    view: &mut SettingsView,
    workspace: &SavedWorkspace,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let chosen = workspace
        .preferred_shell_id
        .clone()
        .filter(|it| it != LOGIN_SHELL_ID);
    let mut rows = vec![
        FoundChoices {
            id: "terminal-default-shell",
            refresh_id: "terminal-refresh-shells",
            label: t!("terminal-default-shell"),
            info: t!("terminal-default-shell-info"),
            options: shell_options(chosen.as_deref(), known_shells(None, cx)),
            chosen: &chosen,
            write: Rc::new(|id: Option<String>, cx: &mut App| {
                write_store(|store| store.set_preferred_shell(id.as_deref()), cx);
            }),
        }
        .row(view, colors, cx),
    ];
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
        let login_shell = login_shell(known_shells(None, cx));
        if let Some(problem) =
            custom_shell_problem(&workspace.custom_shell_path, &login_shell, is_runnable_file)
        {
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

/// A row whose pop-up is titled by the chosen option, with `beside` at its right.
#[expect(clippy::too_many_arguments, reason = "each is one part of the row")]
fn pop_up_row<T: Clone + PartialEq + 'static>(
    view: &SettingsView,
    id: &'static str,
    label: String,
    info: String,
    options: Vec<(String, T)>,
    chosen: &T,
    write: ChoiceWrite<T>,
    beside: Option<AnyElement>,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> FormRow {
    let title = title_of(&options, chosen);
    let items = view.choices(options, chosen, write, colors, cx);
    let pop_up = view.pop_up(id, label.clone(), title, true, items, colors, cx);
    let controls = std::iter::once(pop_up).chain(beside).collect();
    labelled_row(id, label, Some(info.into()), controls, colors)
}

/// A pop-up of what was looked up on this machine, beside the button that
/// looks again.
struct FoundChoices<'a> {
    id: &'static str,
    refresh_id: &'static str,
    label: String,
    info: String,
    options: Vec<(String, Option<String>)>,
    chosen: &'a Option<String>,
    write: ChoiceWrite<Option<String>>,
}

impl FoundChoices<'_> {
    fn row(
        self,
        view: &SettingsView,
        colors: SettingsColors,
        cx: &Context<SettingsView>,
    ) -> FormRow {
        let help = t!("action-refresh");
        let refresh = glyph_button(self.refresh_id, Icon::Refresh, help, colors)
            .on_click(|_, _, cx| refresh_tools(None, cx))
            .into_any_element();
        pop_up_row(
            view,
            self.id,
            self.label,
            self.info,
            self.options,
            self.chosen,
            self.write,
            Some(refresh),
            colors,
            cx,
        )
    }
}

pub(super) fn reveal_button(id: &'static str, path: PathBuf, colors: SettingsColors) -> AnyElement {
    glyph_button(
        id,
        Icon::MagnifyingGlass,
        reveal_in_file_browser_label(),
        colors,
    )
    .on_click(move |_, _, cx| multishell_platform::reveal_in_file_browser(&path, cx))
    .into_any_element()
}

pub(super) fn title_of<T: PartialEq>(options: &[(String, T)], chosen: &T) -> String {
    options
        .iter()
        .find(|(_, value)| value == chosen)
        .map(|(label, _)| label.clone())
        .unwrap_or_default()
}

pub(crate) fn set_state_notifies(state: NotifiableState, is_on: bool, cx: &mut App) {
    let before = saved(cx, |it| it.notification_preference);
    let mut changed = before;
    changed.set(state, is_on);
    write_store(|store| store.set_notification_preference(changed), cx);
    ask_permission_if_turned_on(before, changed, cx);
}

fn notifications(
    view: &mut SettingsView,
    workspace: &SavedWorkspace,
    colors: SettingsColors,
    cx: &App,
) -> Vec<AnyElement> {
    let preference = workspace.notification_preference;
    let mut rows = Vec::new();
    for &state in NotifiableState::ALL {
        let (id, label, info) = match state {
            NotifiableState::Attention => (
                "notifications-attention",
                t!("state-attention"),
                t!("notifications-attention-info"),
            ),
            NotifiableState::Failed => (
                "notifications-error",
                t!("state-error"),
                t!(
                    "notifications-error-info",
                    seconds = SHORTEST_NOTIFIED_SECONDS
                ),
            ),
            NotifiableState::Done => (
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
                set_state_notifies(state, is_on, cx);
            },
            colors,
        ));
    }
    let location = notification_settings_location();
    let caption = permission_caption(known_permission(cx), location.as_deref());
    rows.push(FormRow::Caption(caption.into()));
    vec![titled(t!("notifications-section-states"), rows, colors)]
}

#[cfg(test)]
mod tests {
    use multishell_core::model::project::Project;
    use multishell_core::model::worktree::{Worktree, WorktreeId};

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
    fn a_blank_custom_shell_path_names_the_hosts_login_shell_and_a_missing_one_would_fail() {
        let login = login_shell(Some(&zsh_only(true)));
        assert_eq!(
            custom_shell_problem("  ", &login, |_| true),
            Some(t!("shell-path-blank", shell = "/opt/bin/fish"))
        );
        assert_eq!(
            custom_shell_problem("/nowhere/nu", &login, |_| false),
            Some(t!("shell-path-not-executable"))
        );
        assert_eq!(custom_shell_problem("/bin/zsh", &login, |_| true), None);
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
    fn the_prefix_example_names_the_branch_with_the_prefix_put_before() {
        let example = prefix_example("kp/ ").unwrap_or_default();
        assert!(example.contains("kp/tabs"), "{example}");
    }

    #[test]
    fn the_worktrees_no_block_was_left_for_are_named_with_their_project() {
        let mut workspace = SavedWorkspace::default();
        assert_eq!(worktrees_without_ports_caption(&workspace), None);

        let project = Project::new(Path::new("/repos/acme"));
        for folder in ["/repos/acme", "/trees/login"] {
            let mut worktree =
                Worktree::new(Path::new(folder), project.id().clone(), "abc".to_owned());
            worktree.branch = Some("login".to_owned());
            workspace.worktrees.push(worktree);
        }
        workspace.projects.push(project);
        workspace
            .port_blocks
            .insert(WorktreeId::new("/repos/acme"), 0);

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
    fn worktrees_no_block_was_left_for_are_listed_as_a_sentence_lists_them() {
        let mut workspace = SavedWorkspace::default();
        let project = Project::new(Path::new("/repos/acme"));
        let mut listed_with = |branch: &str| {
            let folder = Path::new("/trees").join(branch);
            let mut worktree = Worktree::new(&folder, project.id().clone(), "abc".to_owned());
            worktree.branch = Some(branch.to_owned());
            workspace.worktrees.push(worktree);
            worktrees_without_ports_caption(&workspace).unwrap_or_default()
        };
        for (branch, names) in [
            ("a", "for a,"),
            ("b", "for a and b,"),
            ("c", "for a, b, and c,"),
            ("d", "for a, b, c, and d,"),
        ] {
            let caption = listed_with(branch);
            assert!(caption.contains(names), "{caption}");
        }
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
