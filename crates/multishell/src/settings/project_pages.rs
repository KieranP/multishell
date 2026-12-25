//! A project's pages: its own values beside the global ones they override,
//! its hooks, actions and integrations.

mod actions;
mod hooks;

use std::path::Path;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, SharedString, Window, div, prelude::*, px};
use multishell_core::integrations::agents::{CUSTOM_ID, NONE_ID, effective_id};
use multishell_core::integrations::shells::LOGIN_SHELL_ID;
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::{
    ProjectSettings, ServiceIntegration, SharedProjectSettings, ShortcutCommand, WorktreeSortOrder,
};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::{
    SettingsButtonStyle, field_box, glyph_button, info_button, path_text, switch, text_button,
};
use multishell_ui::components::settings_style::form::{
    FormRow, ROW_TEXT_SIZE, caption, group, label_with_info, labelled_row,
};
use multishell_ui::icons::Icon;

use super::app_pages::{agent_options, reveal_button, shell_options, title_of};
use super::host_tools::{
    has_git, known_service_tool, known_shells, refresh_tools, service_tool_caption,
};
use super::inherited::{FollowedValue, Inherited, container_caption, on_off, prefix_caption};
use super::location::SettingsSection;
use super::override_table::{
    column_headings, override_columns, override_start_button, put_back_button,
};
use super::project_icon::icon_group;
use super::trust_card::trust_card;
use super::window::{FieldShape, SettingsView};
use crate::abbreviated_path::abbreviated_path;
use crate::agent_launch::known_agents;
use crate::alert_words::settings_not_exported;
use crate::alerts::show_alert;
use crate::app::home_directory;
use crate::git_state::{DefaultBranchSearch, default_branch_search, detected_default_branch_of};
use crate::hosts::Hosts;
use crate::menus::keys_in_parentheses;
use crate::questions::{Confirmation, confirm};
use crate::services;
use crate::shared_settings::{self, project_in_force, settings_in_file};
use crate::sidebar::order_name;
use crate::words::t;
use crate::workspace::workspace_window;
use crate::workspace_state::{change_project_settings, saved_workspace};

/// With no git on its host no scan will ever say.
fn base_branch_search<'a>(project: &Project, cx: &'a App) -> DefaultBranchSearch<'a> {
    match default_branch_search(project.id(), cx) {
        DefaultBranchSearch::Looking if !has_git(project.host.as_deref(), cx) => {
            DefaultBranchSearch::NoneFound
        }
        search => search,
    }
}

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

/// `detected` is what the scan found with the override set aside, which
/// `search` is not.
fn detected_default_branch(search: DefaultBranchSearch, detected: Option<&str>) -> String {
    match (search, detected) {
        (DefaultBranchSearch::Looking, _) => t!("inherited-detecting"),
        (_, Some(branch)) => t!("inherited-detected", branch = branch),
        (_, None) => t!("inherited-not-detected"),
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

/// A row whose override is text on the project's settings.
struct TextOverride {
    id: &'static str,
    label: String,
    info: String,
    followed: FollowedValue,
    /// What the override starts as.
    seed: String,
    placeholder: Option<String>,
    is_monospaced: bool,
    caption: Option<String>,
    read: fn(&ProjectSettings) -> Option<&str>,
    set: fn(&mut ProjectSettings, Option<String>),
}

struct ProjectPage<'a> {
    workspace: &'a SavedWorkspace,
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
                    put_back_button(
                        SharedString::from(format!("{}-use-global", row.id)),
                        t!("project-use-global"),
                        colors,
                    )
                    .on_click(cx.listener(move |view, _, _, cx| {
                        change_project_settings(&cleared, &clear, cx);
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
                .on_click(move |_, _, cx| change_project_settings(&id, &start, cx))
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
    fn refresh_button(&self, id: &'static str) -> AnyElement {
        let host = self.project.host.clone();
        glyph_button(id, Icon::Refresh, t!("action-refresh"), self.colors)
            .on_click(move |_, _, cx| refresh_tools(host.clone(), cx))
            .into_any_element()
    }

    #[expect(clippy::too_many_arguments, reason = "each is one part of the cell")]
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
                change_project_settings(&project, move |settings| write(value, settings), cx);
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
            switch(id, label, is_on, is_enabled, self.colors)
                .when(is_enabled, |switch| {
                    switch.on_click(move |_, _, cx| {
                        let write = write.clone();
                        change_project_settings(
                            &project,
                            move |settings| write(!is_on, settings),
                            cx,
                        );
                    })
                })
                .into_any_element(),
        ]
    }

    fn general(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let colors = self.colors;
        let folder = self.project.folder().to_path_buf();
        let home = home_directory().filter(|_| self.project.host.is_none());
        let shown = abbreviated_path(&folder, home.as_deref());
        let mut repository = vec![path_text(shown.into(), colors)];
        if self.project.host.is_none() {
            repository.push(reveal_button("project-reveal", folder, colors));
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
            glyph_button(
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
                labelled_row(
                    "project-repository",
                    t!("project-repository"),
                    None,
                    repository,
                    colors,
                ),
                labelled_row(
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
                            .iter()
                            .copied()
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
                        text_button(
                            "project-export",
                            t!("action-export"),
                            SettingsButtonStyle::Plain,
                            true,
                            colors,
                        )
                        .on_click({
                            let id = id.clone();
                            move |_, window, cx| export(&id, window, cx)
                        }),
                    )
                    .child(info_button(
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
                            SettingsButtonStyle::Destructive,
                            true,
                            colors,
                        )
                        .on_click(move |_, window, cx| confirm_removal(&id, &name, window, cx)),
                    )
                    .child(info_button(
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
        let directory = Inherited::new(
            self.file_in_force.worktree_directory.clone(),
            defaults.worktree_directory.clone(),
        );
        let path = self.text_row(
            view,
            TextOverride {
                id: "project-worktree-path",
                label: t!("project-worktree-path"),
                info: t!("project-worktree-path-info"),
                followed: directory
                    .shown_or(t!("inherited-default"))
                    .set_on(SettingsSection::WorktreesNew),
                seed: directory.value.clone(),
                placeholder: None,
                is_monospaced: false,
                caption: Some(container_caption(
                    &self.in_force,
                    directory.is_from_file && settings.worktree_directory.is_none(),
                    &defaults,
                    home.as_deref(),
                )),
                read: |settings| settings.worktree_directory.as_deref(),
                set: |settings, text| settings.worktree_directory = text,
            },
            window,
            cx,
        );
        let inherited_prefix = Inherited::new(
            self.file_in_force.branch_prefix.clone(),
            defaults.branch_prefix.clone(),
        );
        let prefix = self.text_row(
            view,
            TextOverride {
                id: "project-branch-prefix",
                label: t!("project-branch-prefix"),
                info: t!("project-branch-prefix-info"),
                followed: inherited_prefix
                    .shown_or(t!("worktrees-prefix-none"))
                    .set_on(SettingsSection::WorktreesNew),
                seed: inherited_prefix.value.clone(),
                placeholder: Some(t!("worktrees-prefix-none")),
                is_monospaced: false,
                caption: Some(prefix_caption(
                    &self.in_force,
                    inherited_prefix.is_from_file && settings.branch_prefix.is_none(),
                    &defaults,
                    home.as_deref(),
                )),
                read: |settings| settings.branch_prefix.as_deref(),
                set: |settings, text| settings.branch_prefix = text,
            },
            window,
            cx,
        );
        let search = base_branch_search(self.project, cx);
        let branch_caption = default_branch_caption(search);
        let detected =
            detected_default_branch(search, detected_default_branch_of(self.project.id(), cx));
        let branch_in_force = services::trunk_or_usual(self.project.id(), cx);
        let inherited_branch =
            Inherited::new(self.file_in_force.default_branch.clone(), String::new());
        let followed_branch = match inherited_branch.is_from_file {
            true => inherited_branch.shown_or(t!("option-none")),
            false => FollowedValue::global(detected),
        };
        let branch = self.text_row(
            view,
            TextOverride {
                id: "project-default-branch",
                label: t!("project-default-branch"),
                info: t!("project-default-branch-info"),
                followed: followed_branch,
                seed: branch_in_force,
                placeholder: Some("main".to_owned()),
                is_monospaced: false,
                caption: Some(branch_caption),
                read: |settings| settings.default_branch.as_deref(),
                set: |settings, text| settings.default_branch = text,
            },
            window,
            cx,
        );
        let has_agent = self.workspace.effective_agent_id(self.project).is_some();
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
                    cell.push(self.refresh_button("project-shell-refresh"));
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
    #[expect(clippy::too_many_arguments, reason = "each is one part of the row")]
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

    /// A row whose override is typed into a field filling its cell.
    fn text_row(
        &self,
        view: &mut SettingsView,
        text: TextOverride,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> FormRow {
        let TextOverride {
            id,
            label,
            read,
            set,
            ..
        } = text;
        let own = read(self.settings()).is_some().then(|| {
            let project = self.id();
            let read_from = project.clone();
            let field = view.field(
                id,
                label.clone(),
                move |cx| {
                    let settings = project_settings(&read_from, cx);
                    read(&settings).unwrap_or_default().to_owned()
                },
                text.placeholder,
                FieldShape::OneLine,
                Rc::new(move |typed, cx| {
                    let write = |settings: &mut _| set(settings, Some(typed.to_owned()));
                    change_project_settings(&project, write, cx);
                }),
                window,
                cx,
            );
            vec![field_box(&field, text.is_monospaced, self.colors).into_any_element()]
        });
        self.override_row(
            OverrideRow {
                id,
                label,
                info: text.info,
                followed: text.followed,
                own,
                caption: text.caption,
            },
            move |settings| set(settings, Some(text.seed.clone())),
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
        let agent_id = self
            .workspace
            .effective_agent_id(self.project)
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
                    cell.push(self.refresh_button("project-agent-refresh"));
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
        self.text_row(
            view,
            TextOverride {
                id: "project-flags",
                label: t!("project-flags"),
                info: t!("project-flags-info"),
                followed,
                seed: seed_flags,
                placeholder: Some(t!("agents-flags-none")),
                is_monospaced: true,
                caption: None,
                read: |settings| settings.agent_flags.as_deref(),
                set: |settings, text| settings.agent_flags = text,
            },
            window,
            cx,
        )
    }

    fn integrations(&self, view: &mut SettingsView, cx: &App) -> Vec<AnyElement> {
        let has_git = has_git(self.project.host.as_deref(), cx);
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
            let status = known_service_tool(integration, cx);
            let switch = view.switch_row(
                id,
                label,
                Some(info),
                self.settings().enables(integration),
                true,
                move |is_on, cx| {
                    change_project_settings(
                        &project,
                        |settings| settings.set_integration(integration, is_on),
                        cx,
                    );
                },
                self.colors,
            );
            let has_homebrew = cfg!(target_os = "macos");
            let caption = service_tool_caption(integration, status, has_git, has_homebrew);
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
                drop(show_alert(&words, window, cx));
            });
        })
        .detach();
}

/// As the sidebar's Remove Project…, asked on the Settings window.
fn confirm_removal(id: &ProjectId, name: &str, window: &mut Window, cx: &mut App) {
    let live_terminals = workspace_window(cx)
        .and_then(|window| window.read(cx).ok())
        .map_or(0, |workspace| {
            let panes = workspace.panes().read(cx);
            crate::projects::live_terminals_closed_by_removing(id, panes, cx)
        });
    let answer = confirm(
        Confirmation::RemoveProject(id.clone()),
        &t!("project-removal-title", name = name.to_owned()),
        &crate::projects::removal_message(live_terminals),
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
    use super::*;
    use crate::git_state::default_branch_for_test;
    use crate::settings::host_tools::hear_whether_git_is_missing;

    #[test]
    fn the_default_branch_is_looked_for_until_a_scan_names_it_or_finds_none() {
        let main = default_branch_for_test("origin/main");
        let words = |search, detected| {
            (
                detected_default_branch(search, detected),
                default_branch_caption(search),
            )
        };
        assert_eq!(
            words(DefaultBranchSearch::Looking, None),
            (t!("inherited-detecting"), t!("project-merge-base-finding"))
        );
        assert_eq!(
            words(DefaultBranchSearch::NoneFound, None),
            (t!("inherited-not-detected"), t!("project-no-merge-base"))
        );
        assert_eq!(
            words(DefaultBranchSearch::Found(&main), Some("main")),
            (
                t!("inherited-detected", branch = "main"),
                t!("project-merges-measured", branch = "origin/main")
            )
        );
    }

    #[test]
    fn a_base_branch_is_not_looked_for_on_a_host_without_git() {
        gpui::TestAppContext::single().update(|cx| {
            let project = Project::new(Path::new("/repos/demo"));
            assert_eq!(
                base_branch_search(&project, cx),
                DefaultBranchSearch::Looking
            );

            hear_whether_git_is_missing(None, true, cx);

            assert_eq!(
                base_branch_search(&project, cx),
                DefaultBranchSearch::NoneFound
            );
        });
    }

    #[test]
    fn detection_is_shown_whatever_the_override_names() {
        let develop = default_branch_for_test("develop");
        let main = t!("inherited-detected", branch = "main");

        for in_force in [
            DefaultBranchSearch::Found(&develop),
            DefaultBranchSearch::NoneFound,
        ] {
            assert_eq!(detected_default_branch(in_force, Some("main")), main);
            assert_eq!(
                detected_default_branch(in_force, None),
                t!("inherited-not-detected")
            );
        }
    }
}
