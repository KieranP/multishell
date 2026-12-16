//! A project's pages: its own values beside the global ones they override,
//! its hooks, actions and integrations.

use std::path::Path;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, DragMoveEvent, SharedString, Window, div, prelude::*, px};
use multishell_core::integrations::shells::LOGIN_SHELL_ID;
use multishell_core::model::project::{HostName, Project, ProjectId};
use multishell_core::model::settings::{
    ProjectAction, ProjectSettings, ServiceIntegration, SharedProjectSettings, ShortcutCommand,
    WorktreeSortOrder,
};
use multishell_core::model::workspace::Workspace;
use multishell_core::shared::agents::{CUSTOM_ID, NONE_ID, effective_id};
use multishell_core::shared::worktree_placeholder::WorktreePlaceholder;
use uuid::Uuid;

use super::action_drag::{self, DraggedAction};
use super::action_keys;
use super::app_pages::{agent_options, refresh_agents, shell_options, title_of};
use super::colors::SettingsColors;
use super::controls::{
    CONTROL_LINE_HEIGHT, field_box, info_button, override_start_button, path_text, symbol_button,
    text_button, tight_symbol_button,
};
use super::copy_button::CopyButton;
use super::form::{
    COLUMN_SPACING, CONTROL_TEXT_SIZE, FormRow, ROW_TEXT_SIZE, SMALL_TEXT_SIZE, caption,
    column_heading, column_headings, group, group_with_info, label_with_info, labeled,
    override_columns,
};
use super::host_tools::{find_shells, known_service_tool, known_shells, service_tool_caption};
use super::inherited::{FollowedValue, Inherited, container_caption, on_off, prefix_caption};
use super::location::SettingsSection;
use super::project_icon::icon_group;
use super::trust_card::trust_card;
use super::window::{FieldShape, SettingsView, write_store};
use crate::agent_launch::known_agents;
use crate::alert_words::settings_not_exported;
use crate::alerts::show_alert;
use crate::appearance::MONOSPACED_FAMILY;
use crate::components::row_insertion::insertion_line;
use crate::components::screen_reader::{DisabledControl, read_text, undrawn_button};
use crate::components::tooltip::WithTooltip;
use crate::git_state::{DefaultBranchSearch, default_branch_search};
use crate::hosts::Hosts;
use crate::icons::Icon;
use crate::menus::keys_in_parentheses;
use crate::metrics::HAIRLINE_THICKNESS;
use crate::project_actions;
use crate::questions::{Confirmation, confirm};
use crate::services;
use crate::shared_settings::{
    self, project_in_force, settings_in_file, with_hidden_characters_spelled_out,
};
use crate::sidebar::order_name;
use crate::words::t;
use crate::workspace_state::saved_workspace;

fn default_branch_caption(search: DefaultBranchSearch) -> String {
    match search {
        DefaultBranchSearch::Found(branch) => {
            t!(
                "project-merges-measured",
                branch = branch.short_name.as_str()
            )
        }
        DefaultBranchSearch::NoneFound => t!("project-no-merge-base"),
        DefaultBranchSearch::Looking => t!("project-merge-base-finding"),
    }
}

fn detected_default_branch(search: DefaultBranchSearch) -> String {
    match search {
        DefaultBranchSearch::Found(branch) => {
            t!(
                "inherited-detected",
                branch = branch.name_without_remote.as_str()
            )
        }
        DefaultBranchSearch::NoneFound => t!("inherited-not-detected"),
        DefaultBranchSearch::Looking => t!("inherited-detecting"),
    }
}

const SCRIPT_LABEL_GAP: f32 = 4.0;
const SCRIPT_ROW_VERTICAL_INSET: f32 = 2.0;
const SCRIPT_VERTICAL_INSET: f32 = 4.0;
const SCRIPT_SIDE_INSET: f32 = 9.0;
const SCRIPT_RADIUS: f32 = 5.0;
/// AppKit's is 13 pt; at 14 four whole lines fill the box's 56 pt.
const SCRIPT_LINE_HEIGHT: f32 = 14.0;
const ACTION_NAME_WIDTH: f32 = 130.0;
const ACTION_KEYS_WIDTH: f32 = 120.0;
const ACTION_KEYS_SPACING: f32 = 6.0;
const ACTION_HANDLE_SPACING: f32 = 6.0;
const ACTION_NOTE_GAP: f32 = 2.0;

/// An action row's index, whether it is the row in the air, and the edge
/// its insertion line is on, `None` for no line.
#[derive(Clone, Copy)]
struct RowPlace {
    index: usize,
    is_last: bool,
    is_dragged: bool,
    line_after: Option<bool>,
}

/// The variables a hook runs with, in the order the Environment part lists them.
pub(crate) const HOOK_VARIABLES: [WorktreePlaceholder; 5] = [
    WorktreePlaceholder::ProjectPath,
    WorktreePlaceholder::ProjectName,
    WorktreePlaceholder::WorktreePath,
    WorktreePlaceholder::Branch,
    WorktreePlaceholder::Port,
];

fn hook_variable_meaning(variable: WorktreePlaceholder) -> String {
    match variable {
        WorktreePlaceholder::ProjectPath => t!("hook-variable-project-path"),
        WorktreePlaceholder::ProjectName => t!("hook-variable-project-name"),
        WorktreePlaceholder::WorktreePath => t!("hook-variable-worktree-path"),
        WorktreePlaceholder::Branch => t!("hook-variable-branch"),
        WorktreePlaceholder::Port | WorktreePlaceholder::WorktreeName => t!("hook-variable-port"),
    }
}

/// The page's groups for `section` in the project at `id`.
pub(super) fn groups(
    view: &mut SettingsView,
    id: &ProjectId,
    section: SettingsSection,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<AnyElement> {
    let Some(workspace) = saved_workspace(cx).cloned() else {
        return Vec::new();
    };
    let Some(project) = workspace.project(id).cloned() else {
        return Vec::new();
    };
    let file = settings_in_file(id, cx).cloned().unwrap_or_default();
    let page = ProjectPage {
        workspace: &workspace,
        project: &project,
        in_force: project_in_force(&project, cx),
        file_in_force: project.settings.shared_settings_in_force(&file),
        file,
        colors,
    };
    let trust = trust_card(&project, section, colors, cx);
    let groups = match section {
        SettingsSection::General => page.general(view, window, cx),
        SettingsSection::Worktrees => page.worktrees(view, window, cx),
        SettingsSection::HooksCreate => page.hooks_create(view, window, cx),
        SettingsSection::HooksDelete => page.hooks_delete(view, window, cx),
        SettingsSection::HooksEnvironment => page.hooks_environment(),
        SettingsSection::Terminal => page.terminal(view, cx),
        SettingsSection::Agents => page.agents(view, window, cx),
        SettingsSection::Actions => page.actions(view, window, cx),
        SettingsSection::Integrations => page.integrations(view, cx),
        _ => Vec::new(),
    };
    trust.into_iter().chain(groups).collect()
}

/// Rewrites the project's settings and saves; a project gone by then is left alone.
pub(super) fn write_project(
    id: &ProjectId,
    change: impl FnOnce(&mut ProjectSettings),
    cx: &mut App,
) {
    let Some(mut settings) = saved_workspace(cx)
        .and_then(|it| it.project(id))
        .map(|it| it.settings.clone())
    else {
        return;
    };
    change(&mut settings);
    write_store(|store| store.set_project_settings(id, settings), cx);
}

fn project_settings(id: &ProjectId, cx: &App) -> ProjectSettings {
    saved_workspace(cx)
        .and_then(|it| it.project(id))
        .map(|it| it.settings.clone())
        .unwrap_or_default()
}

/// One table row: the setting, what the project follows, and its own value
/// or the button that starts one.
struct OverrideRow {
    id: &'static str,
    label: String,
    info: String,
    followed: FollowedValue,
    own: Option<Vec<AnyElement>>,
    caption: Option<String>,
}

struct ProjectPage<'a> {
    workspace: &'a Workspace,
    project: &'a Project,
    in_force: Project,
    /// What the repository's file says, trusted or not.
    file: SharedProjectSettings,
    file_in_force: SharedProjectSettings,
    colors: SettingsColors,
}

impl ProjectPage<'_> {
    fn id(&self) -> ProjectId {
        self.project.id().clone()
    }

    fn settings(&self) -> &ProjectSettings {
        &self.project.settings
    }

    fn table(&self, title: String, rows: Vec<FormRow>) -> AnyElement {
        let headings = column_headings(
            title.into(),
            t!("project-column-global").into(),
            t!("project-column-override").into(),
            self.colors,
        );
        group(
            None,
            std::iter::once(headings).chain(rows).collect(),
            self.colors,
        )
    }

    /// `start` seeds the override with the value in force; the arrow clears it.
    fn override_row(
        &self,
        row: OverrideRow,
        start: impl Fn(&mut ProjectSettings) + 'static,
        clear: impl Fn(&mut ProjectSettings) + 'static,
        cx: &Context<SettingsView>,
    ) -> FormRow {
        let colors = self.colors;
        let is_overridden = row.own.is_some();
        let id = self.id();
        let cell: Vec<AnyElement> = match row.own {
            Some(mut controls) => {
                let cleared = id.clone();
                controls.push(
                    symbol_button(
                        SharedString::from(format!("{}-use-global", row.id)),
                        Icon::UseGlobal,
                        t!("project-use-global"),
                        colors,
                    )
                    .on_click(cx.listener(move |view, _, _, cx| {
                        write_project(&cleared, &clear, cx);
                        view.forget_field(row.id);
                    }))
                    .into_any_element(),
                );
                controls
            }
            None => vec![
                override_start_button(
                    row.id,
                    t!("project-override-help", setting = row.label.clone()),
                    colors,
                )
                .on_click(move |_, _, cx| write_project(&id, &start, cx))
                .into_any_element(),
            ],
        };
        let name = div()
            .flex()
            .flex_row()
            .items_center()
            .child(label_with_info(
                row.id,
                row.label.clone().into(),
                Some(row.info.into()),
                colors,
            ))
            .when(is_overridden, |name| {
                name.font_weight(gpui::FontWeight::SEMIBOLD)
            })
            .into_any_element();
        FormRow::Row(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(override_columns(
                    name,
                    row.followed.cell(row.id, colors, cx),
                    cell,
                ))
                .children(row.caption.map(|it| caption(it.into(), colors)))
                .into_any_element(),
        )
    }

    /// Looks again on the project's own host for what a pop-up lists.
    fn refresh_button(
        &self,
        id: &'static str,
        look_again: impl Fn(Option<HostName>, &mut App) + 'static,
    ) -> AnyElement {
        let host = self.project.host.clone();
        symbol_button(id, Icon::Refresh, t!("action-refresh"), self.colors)
            .on_click(move |_, _, cx| look_again(host.clone(), cx))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn pop_up_cell<T: Clone + PartialEq + 'static>(
        &self,
        view: &SettingsView,
        id: &'static str,
        label: String,
        options: Vec<(String, T)>,
        chosen: T,
        write: impl Fn(T, &mut ProjectSettings) + 'static,
        cx: &Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let title = title_of(&options, &chosen);
        let project = self.id();
        let write = Rc::new(write);
        let items = view.choices(
            options,
            &chosen,
            Rc::new(move |value: T, cx: &mut App| {
                let write = write.clone();
                write_project(&project, move |settings| write(value, settings), cx);
            }),
            self.colors,
            cx,
        );
        vec![view.pop_up(id, label, title, true, items, self.colors, cx)]
    }

    fn switch_cell(
        &self,
        id: &'static str,
        label: String,
        is_on: bool,
        is_enabled: bool,
        write: impl Fn(bool, &mut ProjectSettings) + 'static,
    ) -> Vec<AnyElement> {
        let project = self.id();
        let write = Rc::new(write);
        vec![
            super::controls::switch(id, label, is_on, is_enabled, self.colors)
                .when(is_enabled, |switch| {
                    switch.on_click(move |_, _, cx| {
                        let write = write.clone();
                        write_project(&project, move |settings| write(!is_on, settings), cx);
                    })
                })
                .into_any_element(),
        ]
    }

    /// A text field filling the cell, written as typed.
    #[allow(clippy::too_many_arguments)]
    fn field_cell(
        &self,
        view: &mut SettingsView,
        id: &'static str,
        label: String,
        placeholder: Option<String>,
        is_monospaced: bool,
        read: fn(&ProjectSettings) -> String,
        write: fn(&mut ProjectSettings, &str),
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let project = self.id();
        let read_from = project.clone();
        let field = view.field(
            id,
            label,
            move |cx| read(&project_settings(&read_from, cx)),
            placeholder,
            FieldShape::OneLine,
            Rc::new(move |text, cx| write_project(&project, |settings| write(settings, text), cx)),
            window,
            cx,
        );
        vec![field_box(&field, is_monospaced, self.colors).into_any_element()]
    }

    fn general(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let colors = self.colors;
        let folder = self.project.folder().to_path_buf();
        let home = std::env::home_dir().filter(|_| self.project.host.is_none());
        let shown = crate::workspace::abbreviated_path(&folder, home.as_deref());
        let mut repository = vec![path_text(shown.into(), colors)];
        if self.project.host.is_none() {
            repository.push(
                symbol_button(
                    "project-reveal",
                    Icon::MagnifyingGlass,
                    crate::platform::reveal_in_file_browser_label(),
                    colors,
                )
                .on_click(move |_, _, cx| crate::platform::reveal_in_file_browser(&folder, cx))
                .into_any_element(),
            );
        }
        let count = self.workspace.worktrees_of(self.project.id()).count();
        let refreshed = self.id();
        let worktrees = vec![
            read_text(
                "project-worktrees-discovered",
                t!("project-worktrees-discovered", count = count),
            )
            .text_size(px(ROW_TEXT_SIZE))
            .text_color(colors.text)
            .into_any_element(),
            symbol_button(
                "project-refresh",
                Icon::Refresh,
                t!("project-refresh-from-git"),
                colors,
            )
            .on_click(move |_, _, cx| {
                crate::worktrees::refresh_project_on_request(refreshed.clone(), cx).detach()
            })
            .into_any_element(),
        ];
        let about = group(
            None,
            vec![
                labeled(
                    "project-repository",
                    t!("project-repository"),
                    None,
                    repository,
                    colors,
                ),
                labeled(
                    "project-worktrees",
                    t!("project-worktrees-label"),
                    None,
                    worktrees,
                    colors,
                ),
            ],
            colors,
        );
        let order = Inherited::new(
            self.file_in_force.worktree_sort_order,
            self.workspace.worktree_sort_order,
        );
        let sort = self.override_row(
            OverrideRow {
                id: "project-sort-worktrees",
                label: t!("project-sort-worktrees"),
                info: t!("project-sort-worktrees-info"),
                followed: order.shown_as(order_name(order.value)),
                own: self.settings().worktree_sort_order.map(|order| {
                    self.pop_up_cell(
                        view,
                        "project-sort-worktrees",
                        t!("project-sort-worktrees"),
                        WorktreeSortOrder::ALL
                            .into_iter()
                            .map(|it| (order_name(it), it))
                            .collect(),
                        order,
                        |order, settings| settings.worktree_sort_order = Some(order),
                        cx,
                    )
                }),
                caption: None,
            },
            move |settings| settings.worktree_sort_order = Some(order.value),
            |settings| settings.worktree_sort_order = None,
            cx,
        );
        let active_first = Inherited::new(
            self.file_in_force.shows_active_worktrees_first,
            self.workspace.shows_active_worktrees_first,
        );
        let active = self.bool_row(
            "project-active-first",
            t!("worktrees-active-first"),
            t!("project-active-first-info"),
            active_first.shown(),
            active_first.value,
            self.settings().shows_active_worktrees_first,
            |settings, value| settings.shows_active_worktrees_first = value,
            cx,
        );
        let sidebar = self.table(t!("project-table-sidebar"), vec![sort, active]);
        let icon = icon_group(
            view,
            self.project,
            &self.in_force,
            &self.file,
            colors,
            window,
            cx,
        );
        let id = self.project.id().clone();
        let name = self.project.name();
        let removal = group(
            None,
            vec![FormRow::Row(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        text_button("project-export", t!("action-export"), false, true, colors)
                            .on_click({
                                let id = id.clone();
                                move |_, window, cx| export(&id, window, cx)
                            }),
                    )
                    .child(super::controls::info_button(
                        "project-export",
                        t!(
                            "project-export-info",
                            file = SharedProjectSettings::FILE_NAME
                        )
                        .into(),
                        colors,
                    ))
                    .child(div().flex_1())
                    .child(
                        text_button(
                            "project-remove",
                            t!("action-remove-project"),
                            true,
                            true,
                            colors,
                        )
                        .on_click(move |_, window, cx| confirm_removal(&id, &name, window, cx)),
                    )
                    .child(super::controls::info_button(
                        "project-remove",
                        t!("project-remove-info").into(),
                        colors,
                    ))
                    .into_any_element(),
            )],
            colors,
        );
        vec![about, sidebar, icon, removal]
    }

    fn worktrees(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let defaults = self.workspace.worktree_defaults.clone();
        let settings = self.settings();
        let home = Hosts::client(self.project.host.as_deref(), cx)
            .and_then(|it| it.home().map(Path::to_owned));
        let path_own = settings.worktree_directory.is_some().then(|| {
            self.field_cell(
                view,
                "project-worktree-path",
                t!("project-worktree-path"),
                None,
                false,
                |it| it.worktree_directory.clone().unwrap_or_default(),
                |it, text| it.worktree_directory = Some(text.to_owned()),
                window,
                cx,
            )
        });
        let directory = Inherited::new(
            self.file_in_force.worktree_directory.clone(),
            defaults.worktree_directory.clone(),
        );
        let path = self.override_row(
            OverrideRow {
                id: "project-worktree-path",
                label: t!("project-worktree-path"),
                info: t!("project-worktree-path-info"),
                followed: directory
                    .shown_or(t!("inherited-default"))
                    .set_on(SettingsSection::WorktreesNew),
                own: path_own,
                caption: Some(container_caption(
                    &self.in_force,
                    directory.is_from_file && settings.worktree_directory.is_none(),
                    &defaults,
                    home.as_deref(),
                )),
            },
            move |settings| settings.worktree_directory = Some(directory.value.clone()),
            |settings| settings.worktree_directory = None,
            cx,
        );
        let prefix_own = settings.branch_prefix.is_some().then(|| {
            self.field_cell(
                view,
                "project-branch-prefix",
                t!("project-branch-prefix"),
                Some(t!("worktrees-prefix-none")),
                false,
                |it| it.branch_prefix.clone().unwrap_or_default(),
                |it, text| it.branch_prefix = Some(text.to_owned()),
                window,
                cx,
            )
        });
        let inherited_prefix = Inherited::new(
            self.file_in_force.branch_prefix.clone(),
            defaults.branch_prefix.clone(),
        );
        let prefix = self.override_row(
            OverrideRow {
                id: "project-branch-prefix",
                label: t!("project-branch-prefix"),
                info: t!("project-branch-prefix-info"),
                followed: inherited_prefix
                    .shown_or(t!("worktrees-prefix-none"))
                    .set_on(SettingsSection::WorktreesNew),
                own: prefix_own,
                caption: Some(prefix_caption(
                    &self.in_force,
                    inherited_prefix.is_from_file && settings.branch_prefix.is_none(),
                    &defaults,
                    home.as_deref(),
                )),
            },
            move |settings| settings.branch_prefix = Some(inherited_prefix.value.clone()),
            |settings| settings.branch_prefix = None,
            cx,
        );
        let search = default_branch_search(self.project.folder(), cx);
        let branch_caption = default_branch_caption(search);
        let detected = detected_default_branch(search);
        let detected_name = match search {
            DefaultBranchSearch::Found(branch) => branch.name_without_remote.clone(),
            DefaultBranchSearch::NoneFound | DefaultBranchSearch::Looking => String::new(),
        };
        let branch_own = settings.default_branch.is_some().then(|| {
            self.field_cell(
                view,
                "project-default-branch",
                t!("project-default-branch"),
                Some("main".to_owned()),
                false,
                |it| it.default_branch.clone().unwrap_or_default(),
                |it, text| it.default_branch = Some(text.to_owned()),
                window,
                cx,
            )
        });
        let inherited_branch =
            Inherited::new(self.file_in_force.default_branch.clone(), detected_name);
        let followed_branch = match inherited_branch.is_from_file {
            true => inherited_branch.shown_or(t!("option-none")),
            false => FollowedValue::global(detected),
        };
        let branch = self.override_row(
            OverrideRow {
                id: "project-default-branch",
                label: t!("project-default-branch"),
                info: t!("project-default-branch-info"),
                followed: followed_branch,
                own: branch_own,
                caption: Some(branch_caption),
            },
            move |settings| settings.default_branch = Some(inherited_branch.value.clone()),
            |settings| settings.default_branch = None,
            cx,
        );
        let has_agent = has_agent(self.workspace, settings);
        let global_sends = self.workspace.sends_conflicts_to_preferred_agent_globally();
        let conflicts = self.override_row(
            OverrideRow {
                id: "project-send-conflicts",
                label: t!("worktrees-send-conflicts"),
                info: t!("project-send-conflicts-info"),
                followed: FollowedValue::global(on_off(global_sends))
                    .set_on(SettingsSection::WorktreesExisting),
                own: settings.sends_conflicts_to_preferred_agent.map(|is_on| {
                    self.switch_cell(
                        "project-send-conflicts",
                        t!("worktrees-send-conflicts"),
                        is_on,
                        has_agent,
                        |is_on, settings| {
                            settings.sends_conflicts_to_preferred_agent = Some(is_on);
                        },
                    )
                }),
                caption: (!has_agent).then(|| t!("settings-agent-needed-project")),
            },
            move |settings| settings.sends_conflicts_to_preferred_agent = Some(global_sends),
            |settings| settings.sends_conflicts_to_preferred_agent = None,
            cx,
        );
        vec![
            self.table(
                t!("project-table-new-worktrees"),
                vec![path, prefix, branch],
            ),
            self.table(t!("project-table-updating"), vec![conflicts]),
        ]
    }

    /// A hook or list of paths: a monospaced box of several lines, written as
    /// typed. Blank, it shows `in_file` in grey, whether or not that is trusted.
    #[allow(clippy::too_many_arguments)]
    fn script_row(
        &self,
        view: &mut SettingsView,
        id: &'static str,
        label: String,
        info: String,
        in_file: Option<&str>,
        read: fn(&ProjectSettings) -> String,
        write: fn(&mut ProjectSettings, &str),
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> FormRow {
        let project = self.id();
        let read_from = project.clone();
        let field = view.field(
            id,
            label.clone(),
            move |cx| read(&project_settings(&read_from, cx)),
            in_file.map(with_hidden_characters_spelled_out),
            FieldShape::SeveralLines,
            Rc::new(move |text, cx| write_project(&project, |settings| write(settings, text), cx)),
            window,
            cx,
        );
        FormRow::Row(
            div()
                .flex()
                .flex_col()
                .gap(px(SCRIPT_LABEL_GAP))
                .py(px(SCRIPT_ROW_VERTICAL_INSET))
                .child(label_with_info(
                    id,
                    label.into(),
                    Some(info.into()),
                    self.colors,
                ))
                .child(
                    div()
                        .debug_selector(|| format!("{id}-box"))
                        .py(px(SCRIPT_VERTICAL_INSET - HAIRLINE_THICKNESS))
                        .px(px(SCRIPT_SIDE_INSET - HAIRLINE_THICKNESS))
                        .rounded(px(SCRIPT_RADIUS))
                        .bg(self.colors.field)
                        .border(px(HAIRLINE_THICKNESS))
                        .border_color(self.colors.outline)
                        .font_family(MONOSPACED_FAMILY)
                        .text_size(px(SMALL_TEXT_SIZE))
                        .line_height(px(SCRIPT_LINE_HEIGHT))
                        .child(field),
                )
                .into_any_element(),
        )
    }

    fn hooks_create(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let file = SharedProjectSettings::FILE_NAME;
        let rows = vec![
            self.script_row(
                view,
                "hooks-pre-create",
                t!("hooks-pre-create"),
                t!("hooks-pre-create-info"),
                self.file.pre_create_hook.as_deref(),
                |it| it.pre_create_hook.clone(),
                |it, text| it.pre_create_hook = text.to_owned(),
                window,
                cx,
            ),
            self.script_row(
                view,
                "hooks-linked-paths",
                t!("hooks-linked-paths"),
                t!("hooks-linked-paths-info", file = file),
                self.file.linked_paths.as_deref(),
                |it| it.linked_paths.clone(),
                |it, text| it.linked_paths = text.to_owned(),
                window,
                cx,
            ),
            self.script_row(
                view,
                "hooks-copied-paths",
                t!("hooks-copied-paths"),
                t!("hooks-copied-paths-info", file = file),
                self.file.copied_paths.as_deref(),
                |it| it.copied_paths.clone(),
                |it, text| it.copied_paths = text.to_owned(),
                window,
                cx,
            ),
            self.script_row(
                view,
                "hooks-post-create",
                t!("hooks-post-create"),
                t!("hooks-post-create-info"),
                self.file.post_create_hook.as_deref(),
                |it| it.post_create_hook.clone(),
                |it, text| it.post_create_hook = text.to_owned(),
                window,
                cx,
            ),
        ];
        vec![group(None, rows, self.colors)]
    }

    fn hooks_delete(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let rows = vec![
            self.script_row(
                view,
                "hooks-pre-delete",
                t!("hooks-pre-delete"),
                t!("hooks-pre-delete-info"),
                self.file.pre_delete_hook.as_deref(),
                |it| it.pre_delete_hook.clone(),
                |it, text| it.pre_delete_hook = text.to_owned(),
                window,
                cx,
            ),
            self.script_row(
                view,
                "hooks-post-delete",
                t!("hooks-post-delete"),
                t!("hooks-post-delete-info"),
                self.file.post_delete_hook.as_deref(),
                |it| it.post_delete_hook.clone(),
                |it, text| it.post_delete_hook = text.to_owned(),
                window,
                cx,
            ),
        ];
        vec![group(None, rows, self.colors)]
    }

    fn hooks_environment(&self) -> Vec<AnyElement> {
        let colors = self.colors;
        let rows = HOOK_VARIABLES
            .iter()
            .map(|variable| {
                let name = variable.variable();
                FormRow::Row(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            read_text("hook-variable", name)
                                .font_family(MONOSPACED_FAMILY)
                                .text_size(px(SMALL_TEXT_SIZE)),
                        )
                        .child(CopyButton {
                            text: format!("${name}").into(),
                            colors,
                        })
                        .child(div().flex_1())
                        .child(
                            read_text("hook-variable-meaning", hook_variable_meaning(*variable))
                                .text_size(px(ROW_TEXT_SIZE))
                                .text_color(colors.secondary_text),
                        )
                        .into_any_element(),
                )
            })
            .collect();
        vec![group_with_info(
            "hooks-environment",
            t!("hooks-environment").into(),
            t!("hooks-environment-info").into(),
            rows,
            colors,
        )]
    }

    fn terminal(&self, view: &mut SettingsView, cx: &mut Context<SettingsView>) -> Vec<AnyElement> {
        let settings = self.settings();
        let host = self.project.host.as_deref();
        let shells = known_shells(host, cx).cloned();
        // The global names a file on this machine, so another host's project
        // follows its login shell.
        let global_shell = self
            .workspace
            .preferred_shell_id
            .clone()
            .filter(|it| it != LOGIN_SHELL_ID && host.is_none());
        let global_title = title_of(
            &shell_options(global_shell.as_deref(), shells.as_ref()),
            &global_shell,
        );
        let followed_shell = match host {
            None => FollowedValue::global(global_title).set_on(SettingsSection::Terminal),
            Some(_) => FollowedValue::global(global_title),
        };
        let own_shell = settings
            .preferred_shell_id
            .clone()
            .map(|it| if it == LOGIN_SHELL_ID { None } else { Some(it) });
        let shell = self.override_row(
            OverrideRow {
                id: "project-default-shell",
                label: t!("project-default-shell"),
                info: t!("project-default-shell-info"),
                followed: followed_shell,
                own: own_shell.map(|chosen| {
                    let options = shell_options(chosen.as_deref(), shells.as_ref());
                    let mut cell = self.pop_up_cell(
                        view,
                        "project-default-shell",
                        t!("project-default-shell"),
                        options,
                        chosen,
                        |id, settings| {
                            settings.preferred_shell_id =
                                Some(id.unwrap_or_else(|| LOGIN_SHELL_ID.to_owned()));
                        },
                        cx,
                    );
                    cell.push(self.refresh_button("project-shell-refresh", find_shells));
                    cell
                }),
                caption: None,
            },
            {
                let seed = global_shell;
                move |settings| {
                    settings.preferred_shell_id =
                        Some(seed.clone().unwrap_or_else(|| LOGIN_SHELL_ID.to_owned()))
                }
            },
            |settings| settings.preferred_shell_id = None,
            cx,
        );
        let open_on_select = Inherited::new(
            self.file_in_force.opens_terminal_on_select,
            self.workspace.opens_terminal_on_select,
        );
        let select = self.bool_row(
            "project-open-on-select",
            t!("terminal-open-on-select"),
            t!("project-open-on-select-info"),
            open_on_select.shown().set_on(SettingsSection::Terminal),
            open_on_select.value,
            settings.opens_terminal_on_select,
            |settings, value| settings.opens_terminal_on_select = value,
            cx,
        );
        let open_on_create = Inherited::new(
            self.file_in_force.opens_terminal_on_create,
            self.workspace.opens_terminal_on_create,
        );
        let create = self.bool_row(
            "project-open-on-create",
            t!("terminal-open-on-create"),
            t!("project-open-on-create-info"),
            open_on_create.shown().set_on(SettingsSection::Terminal),
            open_on_create.value,
            settings.opens_terminal_on_create,
            |settings, value| settings.opens_terminal_on_create = value,
            cx,
        );
        vec![
            self.table(t!("terminal-section-new-tabs"), vec![shell]),
            self.table(t!("terminal-section-first-terminal"), vec![select, create]),
        ]
    }

    /// A switch row whose override is `Option<bool>` on the project's settings.
    #[allow(clippy::too_many_arguments)]
    fn bool_row(
        &self,
        id: &'static str,
        label: String,
        info: String,
        followed: FollowedValue,
        seed: bool,
        own: Option<bool>,
        set: fn(&mut ProjectSettings, Option<bool>),
        cx: &Context<SettingsView>,
    ) -> FormRow {
        self.override_row(
            OverrideRow {
                id,
                label: label.clone(),
                info,
                followed,
                own: own.map(|is_on| {
                    self.switch_cell(id, label, is_on, true, move |is_on, settings| {
                        set(settings, Some(is_on))
                    })
                }),
                caption: None,
            },
            move |settings| set(settings, Some(seed)),
            move |settings| set(settings, None),
            cx,
        )
    }

    fn agents(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let settings = self.settings();
        let host_agents = known_agents(self.project.host.as_deref(), cx);
        let global_agent =
            effective_id(self.workspace.preferred_agent_id.as_deref(), None).map(str::to_owned);
        let global_title = title_of(
            &agent_options(global_agent.as_deref(), host_agents),
            &global_agent,
        );
        let agent_id = effective_id(
            global_agent.as_deref(),
            settings.preferred_agent_id.as_deref(),
        )
        .map(str::to_owned);
        let is_global_agent = agent_id == global_agent;
        let options = agent_options(agent_id.as_deref(), host_agents);
        let own_agent = settings
            .preferred_agent_id
            .is_some()
            .then(|| agent_id.clone());
        let agent = self.override_row(
            OverrideRow {
                id: "project-preferred-agent",
                label: t!("project-preferred-agent"),
                info: t!(
                    "project-preferred-agent-info",
                    keys = keys_in_parentheses(
                        ShortcutCommand::NewAgentTab,
                        &self.workspace.shortcut_overrides
                    )
                ),
                followed: FollowedValue::global(global_title)
                    .set_on(SettingsSection::AgentSettings),
                own: own_agent.map(|chosen| {
                    let mut cell = self.pop_up_cell(
                        view,
                        "project-preferred-agent",
                        t!("project-preferred-agent"),
                        options,
                        chosen,
                        |id, settings| {
                            settings.preferred_agent_id =
                                Some(id.unwrap_or_else(|| NONE_ID.to_owned()));
                        },
                        cx,
                    );
                    cell.push(self.refresh_button("project-agent-refresh", |host, cx| {
                        refresh_agents(host.as_deref(), cx);
                    }));
                    cell
                }),
                caption: None,
            },
            move |settings| {
                settings.preferred_agent_id =
                    Some(global_agent.clone().unwrap_or_else(|| NONE_ID.to_owned()))
            },
            |settings| settings.preferred_agent_id = None,
            cx,
        );
        // A custom command is written with its own flags.
        let flags = (agent_id.as_deref() != Some(CUSTOM_ID))
            .then(|| self.flags_row(view, agent_id.as_deref(), is_global_agent, window, cx));
        let auto_start_tab = Inherited::new(
            self.file_in_force.auto_starts_agent,
            self.workspace.auto_starts_agent_globally(),
        );
        let tab = self.bool_row(
            "project-auto-start-tab",
            t!("agents-auto-start-tab"),
            t!("project-auto-start-tab-info"),
            auto_start_tab
                .shown()
                .set_on(SettingsSection::AgentSettings),
            auto_start_tab.value,
            settings.auto_starts_agent,
            |settings, value| settings.auto_starts_agent = value,
            cx,
        );
        let auto_start_create = Inherited::new(
            self.file_in_force.auto_starts_agent_on_create,
            self.workspace.auto_starts_agent_on_create_globally(),
        );
        let create = self.bool_row(
            "project-auto-start-create",
            t!("agents-auto-start-create"),
            t!("project-auto-start-create-info"),
            auto_start_create
                .shown()
                .set_on(SettingsSection::AgentSettings),
            auto_start_create.value,
            settings.auto_starts_agent_on_create,
            |settings, value| settings.auto_starts_agent_on_create = value,
            cx,
        );
        vec![
            self.table(
                t!("agents-section-preferred"),
                [Some(agent), flags, Some(tab), Some(create)]
                    .into_iter()
                    .flatten()
                    .collect(),
            ),
        ]
    }

    fn flags_row(
        &self,
        view: &mut SettingsView,
        agent_id: Option<&str>,
        is_global_agent: bool,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> FormRow {
        let global_flags = agent_id
            .and_then(|id| self.workspace.agent_flags.get(id).cloned())
            .unwrap_or_default();
        let flags_own = self.settings().agent_flags.is_some().then(|| {
            self.field_cell(
                view,
                "project-flags",
                t!("project-flags"),
                Some(t!("agents-flags-none")),
                true,
                |it| it.agent_flags.clone().unwrap_or_default(),
                |it, text| it.agent_flags = Some(text.to_owned()),
                window,
                cx,
            )
        });
        let seed_flags = global_flags.clone();
        let followed = FollowedValue::global(match global_flags.trim().is_empty() {
            true => t!("agents-flags-none"),
            false => global_flags,
        });
        // Agent settings edits the flags of the agent chosen there, and no other's.
        let followed = match agent_id.is_some() && is_global_agent {
            true => followed.set_on(SettingsSection::AgentSettings),
            false => followed,
        };
        self.override_row(
            OverrideRow {
                id: "project-flags",
                label: t!("project-flags"),
                info: t!("project-flags-info"),
                followed,
                own: flags_own,
                caption: None,
            },
            move |settings| settings.agent_flags = Some(seed_flags.clone()),
            |settings| settings.agent_flags = None,
            cx,
        )
    }

    fn actions(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let colors = self.colors;
        let mut rows = vec![action_headings(t!("actions-added-here"), colors)];
        let actions = self.settings().actions.clone();
        if actions.is_empty() {
            rows.push(FormRow::Row(
                read_text("actions-empty", t!("actions-empty"))
                    .text_size(px(ROW_TEXT_SIZE))
                    .text_color(colors.secondary_text)
                    .into_any_element(),
            ));
        }
        let drag = view.action_drag.filter(|_| cx.has_active_drag());
        let order: Vec<Uuid> = actions.iter().map(|it| it.row).collect();
        let line = drag
            .and_then(|drag| drag.destination(&order))
            .map(|(drop, _)| drop);
        for (index, action) in actions.iter().enumerate() {
            let place = RowPlace {
                index,
                is_last: index + 1 == actions.len(),
                is_dragged: drag.is_some_and(|it| it.dragged == action.row),
                line_after: line.filter(|it| it.row == index).map(|it| it.is_after),
            };
            rows.push(self.action_row(view, action, place, window, cx));
        }
        let project = self.id();
        let add = text_button("actions-add", t!("actions-add"), false, true, colors)
            .debug_selector(|| "actions-add".to_owned())
            .on_click(move |_, _, cx| {
                write_project(
                    &project,
                    |settings| settings.actions.push(ProjectAction::new("", "")),
                    cx,
                );
            })
            .into_any_element();
        let info = info_button("actions-add", t!("actions-info").into(), colors);
        rows.push(FormRow::Row(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(add)
                .child(info)
                .into_any_element(),
        ));
        std::iter::once(group(None, rows, colors))
            .chain(self.file_actions_table(view, cx))
            .collect()
    }

    /// The file's actions, read only but for their keys; their names faint
    /// until a yes lets them run.
    fn file_actions_table(
        &self,
        view: &SettingsView,
        cx: &Context<SettingsView>,
    ) -> Option<AnyElement> {
        let colors = self.colors;
        let in_file = self.file.actions.as_deref()?;
        let own = &self.settings().actions;
        let name_color = match self.settings().trusts_shared_settings(&self.file) {
            true => colors.text,
            false => colors.faint_text,
        };
        let title = t!(
            "inherited-from-file",
            file = SharedProjectSettings::FILE_NAME
        );
        let rows = in_file.iter().map(|action| {
            let is_replaced = own
                .iter()
                .any(|it| it.is_filled_in() && it.name == action.name);
            let name = read_text("name", with_hidden_characters_spelled_out(&action.name))
                .text_size(px(ROW_TEXT_SIZE))
                .text_color(name_color);
            // The page's Trust button covers what two lines cut off, so the tooltip holds it.
            let whole_command = with_hidden_characters_spelled_out(&action.command);
            let command = read_text("command", whole_command.clone())
                .debug_selector(|| "file-action-command".to_owned())
                .with_tooltip(whole_command)
                .line_clamp(2)
                .text_ellipsis()
                .font_family(MONOSPACED_FAMILY)
                .text_size(px(CONTROL_TEXT_SIZE))
                .line_height(px(CONTROL_LINE_HEIGHT))
                .text_color(colors.secondary_text);
            let note = is_replaced.then(|| {
                div()
                    .debug_selector(|| "file-action-replaced".to_owned())
                    .child(caption(t!("actions-replaced-by-added-here").into(), colors))
            });
            let keys = action_keys::holds_its_own_keys(action, own).then(|| {
                let held = self.settings().action_shortcuts.keys(&action.name);
                action_keys::keys_cell(view, &self.id(), action, held, colors, cx)
            });
            FormRow::Row(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(ACTION_NOTE_GAP))
                    .child(action_columns(
                        name.into_any_element(),
                        command.into_any_element(),
                        keys.into_iter().collect(),
                    ))
                    .children(note)
                    .into_any_element(),
            )
        });
        let headings = action_headings(title, colors);
        let rows = std::iter::once(headings).chain(rows).collect();
        Some(group(None, rows, colors))
    }

    /// Fields keyed by the action's row id, so a removal above keeps each
    /// field on its own action.
    fn action_row(
        &self,
        view: &mut SettingsView,
        action: &ProjectAction,
        place: RowPlace,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> FormRow {
        let colors = self.colors;
        let row = action.row;
        let project = self.id();
        let name = view.committed_field(
            &format!("action-name-{row}"),
            action.name.clone(),
            t!("actions-name"),
            Rc::new({
                let project = project.clone();
                move |text, cx| project_actions::rename_action(&project, row, text, cx)
            }),
            window,
            cx,
        );
        let command_text = action.command.clone();
        let command = view.field(
            &format!("action-command-{row}"),
            t!("actions-command"),
            move |_| command_text,
            Some(t!("actions-command")),
            FieldShape::OneLine,
            Rc::new({
                let project = project.clone();
                move |text, cx| {
                    write_project(
                        &project,
                        |settings| {
                            if let Some(it) = settings.actions.iter_mut().find(|it| it.row == row) {
                                it.command = text.to_owned();
                            }
                        },
                        cx,
                    )
                }
            }),
            window,
            cx,
        );
        let mut keys: Vec<AnyElement> = Vec::new();
        if action.has_name() {
            let held = self.settings().action_shortcuts.keys(&action.name);
            keys.push(action_keys::keys_cell(
                view, &project, action, held, colors, cx,
            ));
        }
        let removed = project.clone();
        keys.push(
            tight_symbol_button(
                SharedString::from(format!("action-remove-{row}")),
                Icon::MinusCircle,
                t!("actions-remove-help", name = action.name.clone()),
                colors,
            )
            .ml_auto()
            .on_click(move |_, _, cx| project_actions::remove_action(&removed, row, cx))
            .into_any_element(),
        );
        let index = place.index;
        let name_cell = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(ACTION_HANDLE_SPACING))
            .child(
                action_drag::drag_handle(row, &action.name, colors)
                    .debug_selector(move || format!("action-drag-{index}")),
            )
            .child(field_box(&name, false, colors))
            .into_any_element();
        let columns = action_columns(
            name_cell,
            field_box(&command, true, colors).into_any_element(),
            keys,
        );
        let moved = project.clone();
        let move_to = |id, label, destination, is_at_end| {
            let project = project.clone();
            undrawn_button(id, label, move |_, _, cx| {
                write_project(
                    &project,
                    |settings| settings.move_action(row, destination),
                    cx,
                );
            })
            .when(is_at_end, DisabledControl::reads_as_disabled)
        };
        let move_up = move_to(
            "move-up",
            t!("actions-move-up"),
            index.saturating_sub(1),
            index == 0,
        );
        let move_down = move_to(
            "move-down",
            t!("actions-move-down"),
            index + 1,
            place.is_last,
        );
        FormRow::Movable(
            SharedString::from(format!("action-row-{row}")),
            action_drag::drop_target(columns, place.is_dragged)
                .child(move_up)
                .child(move_down)
                .debug_selector(move || format!("action-row-{index}"))
                .when_some(place.line_after, |target, is_after| {
                    target.child(insertion_line(is_after, colors.accent))
                })
                .on_drag_move(cx.listener(
                    move |view, event: &DragMoveEvent<DraggedAction>, _, cx| {
                        let Some(next) =
                            action_drag::drag_after_move(view.action_drag, index, event)
                        else {
                            return;
                        };
                        if view.action_drag != Some(next) {
                            view.action_drag = Some(next);
                            cx.notify();
                        }
                    },
                ))
                .on_drop(cx.listener(move |view, dragged: &DraggedAction, _, cx| {
                    let drag = view.action_drag.take();
                    cx.notify();
                    let Some(drag) = drag.filter(|it| {
                        it.dragged == dragged.0 && it.drop.is_some_and(|drop| drop.row == index)
                    }) else {
                        return;
                    };
                    write_project(
                        &moved,
                        |settings| {
                            let order: Vec<Uuid> =
                                settings.actions.iter().map(|it| it.row).collect();
                            if let Some((_, destination)) = drag.destination(&order) {
                                settings.move_action(drag.dragged, destination);
                            }
                        },
                        cx,
                    );
                }))
                .into_any_element(),
        )
    }

    fn integrations(&self, view: &mut SettingsView, cx: &App) -> Vec<AnyElement> {
        [
            (
                ServiceIntegration::GitHub,
                "integrations-github",
                t!("integrations-github-label"),
                t!("integrations-github-info"),
            ),
            (
                ServiceIntegration::CircleCi,
                "integrations-circleci",
                t!("integrations-circleci-label"),
                t!("integrations-circleci-info"),
            ),
        ]
        .into_iter()
        .map(|(integration, id, label, info)| {
            let project = self.id();
            let host = self.project.host.as_deref();
            let status = known_service_tool(host, integration, cx);
            let switch = view.switch_row(
                id,
                label,
                Some(info),
                self.settings().enables(integration),
                true,
                move |is_on, cx| {
                    write_project(
                        &project,
                        |settings| settings.set_integration(integration, is_on),
                        cx,
                    );
                },
                self.colors,
            );
            let is_on_this_mac = cfg!(target_os = "macos") && host.is_none();
            let caption = service_tool_caption(integration, status, is_on_this_mac);
            let mut rows = vec![switch, FormRow::Caption(caption.into())];
            rows.extend(
                services::repository_fit_caption(&self.id(), integration, cx)
                    .map(|fit| FormRow::Caption(fit.into())),
            );
            group(None, rows, self.colors)
        })
        .collect()
    }
}

fn action_headings(title: String, colors: SettingsColors) -> FormRow {
    FormRow::Row(action_columns(
        column_heading("name-heading", title, colors),
        column_heading("command-heading", t!("actions-column-command"), colors),
        vec![column_heading(
            "keys-heading",
            t!("actions-column-keys"),
            colors,
        )],
    ))
}

/// The Actions page's three columns at one width for its heading and every
/// row: the name, the command taking what is left, and the keys.
fn action_columns(name: AnyElement, command: AnyElement, keys: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(COLUMN_SPACING))
        .child(div().flex_none().w(px(ACTION_NAME_WIDTH)).child(name))
        .child(div().flex_1().min_w_0().child(command))
        .child(
            div()
                .flex_none()
                .w(px(ACTION_KEYS_WIDTH))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(ACTION_KEYS_SPACING))
                .children(keys),
        )
        .into_any_element()
}

/// Whether the project starts an agent: its own choice, else the global's.
fn has_agent(workspace: &Workspace, settings: &ProjectSettings) -> bool {
    effective_id(
        workspace.preferred_agent_id.as_deref(),
        settings.preferred_agent_id.as_deref(),
    )
    .is_some()
}

fn export(project: &ProjectId, window: &mut Window, cx: &mut App) {
    let client = Hosts::of_project(project, cx);
    let project = project.clone();
    window
        .spawn(cx, async move |cx| {
            let outcome = match client {
                Some(client) => shared_settings::export(project, client, cx).await,
                None => Err(settings_not_exported(t!("error-export-host-not-connected"))),
            };
            let Err(words) = outcome else {
                return;
            };
            let _closed = cx.update(|window, cx| {
                drop(show_alert(&words.title, &words.message, window, cx));
            });
        })
        .detach();
}

/// As the sidebar's Remove Project…, asked on the Settings window.
fn confirm_removal(id: &ProjectId, name: &str, window: &mut Window, cx: &mut App) {
    let closed_terminals = saved_workspace(cx)
        .map(|workspace| {
            let closed = crate::projects::worktrees_closed_by_removing(workspace, id);
            workspace
                .sessions
                .iter()
                .filter(|it| closed.contains(&&it.worktree_id))
                .count()
        })
        .unwrap_or(0);
    let answer = confirm(
        Confirmation::RemoveProject(id.clone()),
        &t!("project-removal-title", name = name.to_owned()),
        &crate::projects::removal_message(closed_terminals),
        &t!("project-removal-remove"),
        window,
        cx,
    );
    let id = id.clone();
    cx.spawn(async move |cx| {
        if answer.await {
            cx.update(|cx| {
                crate::projects::remove_project(&id, cx);
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use multishell_daemon::DefaultBranchName;

    use super::*;

    #[test]
    fn the_default_branch_is_looked_for_until_a_scan_names_it_or_finds_none() {
        let main = DefaultBranchName {
            short_name: "origin/main".to_owned(),
            name_without_remote: "main".to_owned(),
        };
        let words = |search| {
            (
                detected_default_branch(search),
                default_branch_caption(search),
            )
        };
        assert_eq!(
            words(DefaultBranchSearch::Looking),
            (t!("inherited-detecting"), t!("project-merge-base-finding"))
        );
        assert_eq!(
            words(DefaultBranchSearch::NoneFound),
            (t!("inherited-not-detected"), t!("project-no-merge-base"))
        );
        assert_eq!(
            words(DefaultBranchSearch::Found(&main)),
            (
                t!("inherited-detected", branch = "main"),
                t!("project-merges-measured", branch = "origin/main")
            )
        );
    }

    #[test]
    fn the_environment_part_lists_the_hook_variables_in_swifts_order() {
        let names: Vec<&str> = HOOK_VARIABLES.iter().map(|it| it.variable()).collect();
        assert_eq!(
            names,
            [
                "MULTISHELL_PROJECT_PATH",
                "MULTISHELL_PROJECT_NAME",
                "MULTISHELL_WORKTREE_PATH",
                "MULTISHELL_BRANCH",
                "MULTISHELL_PORT"
            ]
        );
    }

    #[test]
    fn a_project_follows_the_global_agent_unless_it_opts_out() {
        let workspace = Workspace {
            preferred_agent_id: Some("claude".to_owned()),
            ..Workspace::default()
        };
        let mut settings = ProjectSettings::default();
        assert!(has_agent(&workspace, &settings));
        settings.preferred_agent_id = Some(NONE_ID.to_owned());
        assert!(!has_agent(&workspace, &settings));
    }
}
