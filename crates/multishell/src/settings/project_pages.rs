//! A project's pages: its own values beside the global ones they override,
//! its hooks, actions and integrations.

use std::path::Path;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, DragMoveEvent, PromptLevel, SharedString, Window, div, prelude::*,
    px, svg,
};
use multishell_core::integrations::shells::LOGIN_SHELL_ID;
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::{
    ProjectAction, ProjectSettings, ServiceIntegration, WorktreeSettings, WorktreeSortOrder,
};
use multishell_core::model::workspace::Workspace;
use multishell_core::shared::agents::NONE_ID;
use multishell_core::shared::worktree_placeholder::WorktreePlaceholder;
use uuid::Uuid;

use super::action_drag::{self, DraggedAction};
use super::action_keys;
use super::app_pages::{agent_options, shell_options};
use super::colors::SettingsColors;
use super::controls::{
    field_box, info_button, override_start_button, path_text, symbol_button, text_button,
    tight_symbol_button,
};
use super::form::{
    FormRow, SMALL_TEXT_SIZE, caption, column_headings, global_value, group, label_with_info,
    labeled, override_columns,
};
use super::location::SettingsSection;
use super::window::{SettingsView, write_store};
use crate::agent_launch::{agent_display_name, known_agents};
use crate::components::row_insertion::insertion_line;
use crate::components::tooltip::WithTooltip;
use crate::hosts::Hosts;
use crate::icons::Icon;
use crate::sidebar::{DRAWN_PROJECT_GLYPHS, order_name};
use crate::terminal::MONOSPACED_FAMILY;
use crate::theme::ANSI_SLOT_COUNT;
use crate::words::t;
use crate::workspace::abbreviated_path;
use crate::workspace_state::saved_workspace;
use crate::worktrees::planned_worktree;

/// Where the project's worktrees go, as the path row's caption says.
fn container_caption(
    project: &Project,
    defaults: &WorktreeSettings,
    home: Option<&Path>,
) -> String {
    let settings = project.settings.effective_worktree_settings(defaults);
    let container = settings.worktree_container(&project.name(), project.folder(), home);
    t!(
        "project-resolves-to",
        path = abbreviated_path(&container, home)
    )
}

/// What a typed branch would be named and where it would go, as the prefix row's caption says.
fn prefix_caption(project: &Project, defaults: &WorktreeSettings, home: Option<&Path>) -> String {
    let typed = t!("worktrees-example-branch-name");
    let (branch, folder) = planned_worktree(project, defaults, &typed, true, home);
    t!(
        "project-prefix-example",
        typed = typed,
        branch = branch,
        path = abbreviated_path(&folder, home)
    )
}

/// The branch merges are measured against, once git has named it.
fn default_branch_caption(short_name: Option<&str>) -> String {
    match short_name {
        Some(branch) => t!("project-merges-measured", branch = branch),
        None => t!("project-merge-base-finding"),
    }
}

const ACTION_NAME_WIDTH: f32 = 130.0;
const ACTION_KEYS_WIDTH: f32 = 120.0;
const ACTION_COLUMN_SPACING: f32 = 10.0;
const ACTION_KEYS_SPACING: f32 = 6.0;
const ACTION_HANDLE_SPACING: f32 = 6.0;

/// An action row's index, whether it is the row in the air, and the edge
/// its insertion line is on, `None` for no line.
#[derive(Clone, Copy)]
struct RowPlace {
    index: usize,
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

const PALETTE_CELL_SIDE: f32 = 26.0;
const PALETTE_GLYPH_SIDE: f32 = 15.0;
const PALETTE_SPACING: f32 = 4.0;
const SWATCH_SIDE: f32 = 16.0;
const SELECTED_RING: f32 = 2.0;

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
    let page = ProjectPage {
        workspace: &workspace,
        project: &project,
        colors,
    };
    match section {
        SettingsSection::General => page.general(view, cx),
        SettingsSection::Worktrees => page.worktrees(view, window, cx),
        SettingsSection::HooksCreate => page.hooks_create(view, window, cx),
        SettingsSection::HooksDelete => page.hooks_delete(view, window, cx),
        SettingsSection::HooksEnvironment => page.hooks_environment(),
        SettingsSection::Terminal => page.terminal(view, cx),
        SettingsSection::Agents => page.agents(view, window, cx),
        SettingsSection::Actions => page.actions(view, window, cx),
        SettingsSection::Integrations => page.integrations(view),
        _ => Vec::new(),
    }
}

/// Rewrites the project's settings and saves; a project gone by then is left alone.
fn write_project(id: &ProjectId, change: impl FnOnce(&mut ProjectSettings), cx: &mut App) {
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
    global: String,
    own: Option<Vec<AnyElement>>,
    caption: Option<String>,
}

struct ProjectPage<'a> {
    workspace: &'a Workspace,
    project: &'a Project,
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
                    global_value(row.global, colors),
                    cell,
                ))
                .children(row.caption.map(|it| caption(it.into(), colors)))
                .into_any_element(),
        )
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
        let title = options
            .iter()
            .find(|(_, value)| *value == chosen)
            .map(|(label, _)| label.clone())
            .unwrap_or_default();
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
        placeholder: Option<String>,
        read: fn(&ProjectSettings) -> String,
        write: fn(&mut ProjectSettings, &str),
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let project = self.id();
        let read_from = project.clone();
        let field = view.field(
            id,
            move |cx| read(&project_settings(&read_from, cx)),
            placeholder,
            false,
            Rc::new(move |text, cx| write_project(&project, |settings| write(settings, text), cx)),
            window,
            cx,
        );
        vec![field_box(&field, true, true, self.colors).into_any_element()]
    }

    fn general(&self, view: &mut SettingsView, cx: &mut Context<SettingsView>) -> Vec<AnyElement> {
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
            div()
                .text_size(px(super::form::CONTROL_TEXT_SIZE))
                .text_color(colors.text)
                .child(t!("project-worktrees-discovered", count = count))
                .into_any_element(),
            symbol_button(
                "project-refresh",
                Icon::Refresh,
                t!("project-refresh-from-git"),
                colors,
            )
            .on_click(move |_, _, cx| {
                crate::worktrees::refresh_project(refreshed.clone(), cx).detach()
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
        let global_order = self.workspace.worktree_sort_order;
        let sort = self.override_row(
            OverrideRow {
                id: "project-sort-worktrees",
                label: t!("project-sort-worktrees"),
                info: t!("project-sort-worktrees-info"),
                global: order_name(global_order),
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
            move |settings| settings.worktree_sort_order = Some(global_order),
            |settings| settings.worktree_sort_order = None,
            cx,
        );
        let global_active = self.workspace.shows_active_worktrees_first;
        let active = self.override_row(
            OverrideRow {
                id: "project-active-first",
                label: t!("worktrees-active-first"),
                info: t!("project-active-first-info"),
                global: on_off(global_active),
                own: self.settings().shows_active_worktrees_first.map(|is_on| {
                    self.switch_cell(
                        "project-active-first",
                        t!("worktrees-active-first"),
                        is_on,
                        true,
                        |is_on, settings| {
                            settings.shows_active_worktrees_first = Some(is_on);
                        },
                    )
                }),
                caption: None,
            },
            move |settings| settings.shows_active_worktrees_first = Some(global_active),
            |settings| settings.shows_active_worktrees_first = None,
            cx,
        );
        let sidebar = self.table(t!("project-table-sidebar"), vec![sort, active]);
        let icon = self.icon_group(cx);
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

    /// The glyph palette and the theme's sixteen tints, each a click away.
    fn icon_group(&self, cx: &Context<SettingsView>) -> AnyElement {
        let colors = self.colors;
        let theme = cx.global::<crate::appearance::Appearance>().theme;
        let chosen_glyph = self.settings().icon_glyph.clone();
        let tint = crate::sidebar::icon_tint_slot(self.settings().icon_tint());
        let tint_color = tint.map_or(colors.text, |slot| theme.project_icon_rgb(slot).into());
        let mut seen: Vec<Icon> = Vec::new();
        let mut cells: Vec<AnyElement> = Vec::new();
        let choices = std::iter::once((None, Icon::Folder)).chain(
            DRAWN_PROJECT_GLYPHS
                .iter()
                .filter(|(name, _)| *name != "folder")
                .map(|(name, icon)| (Some(*name), *icon)),
        );
        for (name, icon) in choices {
            if seen.contains(&icon) {
                continue;
            }
            seen.push(icon);
            let is_chosen = chosen_glyph.as_deref() == name
                || (name.is_none()
                    && crate::sidebar::project_glyph(chosen_glyph.as_deref()) == Icon::Folder
                    && chosen_glyph.as_deref().is_none_or(|it| it == "folder"));
            let project = self.id();
            let glyph = name.map(str::to_owned);
            cells.push(
                div()
                    .id(SharedString::from(format!(
                        "project-icon-{}",
                        name.unwrap_or("folder")
                    )))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(PALETTE_CELL_SIDE))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .when(is_chosen, |cell| {
                        cell.border(px(SELECTED_RING)).border_color(colors.accent)
                    })
                    .hover(|cell| cell.bg(colors.well))
                    .on_click(move |_, _, cx| {
                        let glyph = glyph.clone();
                        write_project(&project, move |settings| settings.icon_glyph = glyph, cx);
                    })
                    .child(
                        svg()
                            .path(icon.path())
                            .size(px(PALETTE_GLYPH_SIDE))
                            .text_color(tint_color),
                    )
                    .into_any_element(),
            );
        }
        let palette = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(PALETTE_SPACING))
            .children(cells)
            .into_any_element();
        let mut swatches: Vec<AnyElement> = Vec::new();
        let no_tint = self.id();
        swatches.push(
            div()
                .id("project-tint-none")
                .size(px(SWATCH_SIDE))
                .rounded_full()
                .border(px(1.0))
                .border_color(colors.outline)
                .cursor_pointer()
                .with_tooltip(t!("project-no-tint"))
                .when(tint.is_none(), |swatch| {
                    swatch.border(px(SELECTED_RING)).border_color(colors.accent)
                })
                .on_click(move |_, _, cx| {
                    write_project(&no_tint, |settings| settings.set_icon_tint(None), cx)
                })
                .into_any_element(),
        );
        for slot in 0..ANSI_SLOT_COUNT {
            let project = self.id();
            let color: gpui::Hsla = theme.project_icon_rgb(slot).into();
            swatches.push(
                div()
                    .id(("project-tint", slot))
                    .size(px(SWATCH_SIDE))
                    .rounded_full()
                    .bg(color)
                    .cursor_pointer()
                    .when(tint == Some(slot), |swatch| {
                        swatch.border(px(SELECTED_RING)).border_color(colors.accent)
                    })
                    .on_click(move |_, _, cx| {
                        let stored = i64::try_from(slot).ok();
                        write_project(&project, move |settings| settings.set_icon_tint(stored), cx);
                    })
                    .into_any_element(),
            );
        }
        let tints = div()
            .flex()
            .flex_row()
            .gap(px(PALETTE_SPACING))
            .children(swatches)
            .into_any_element();
        group(
            None,
            vec![
                FormRow::Row(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(label_with_info(
                            "project-icon",
                            t!("project-icon-label").into(),
                            Some(t!("project-icon-info").into()),
                            colors,
                        ))
                        .child(palette)
                        .into_any_element(),
                ),
                FormRow::Row(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .child(label_with_info(
                            "project-tint",
                            t!("project-tint-label").into(),
                            Some(t!("project-tint-info").into()),
                            colors,
                        ))
                        .child(tints)
                        .into_any_element(),
                ),
            ],
            colors,
        )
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
                None,
                |it| it.worktree_directory.clone().unwrap_or_default(),
                |it, text| it.worktree_directory = Some(text.to_owned()),
                window,
                cx,
            )
        });
        let global_path = defaults.worktree_directory.clone();
        let path = self.override_row(
            OverrideRow {
                id: "project-worktree-path",
                label: t!("project-worktree-path"),
                info: t!("project-worktree-path-info"),
                global: defaults.worktree_directory.clone(),
                own: path_own,
                caption: Some(container_caption(self.project, &defaults, home.as_deref())),
            },
            move |settings| settings.worktree_directory = Some(global_path.clone()),
            |settings| settings.worktree_directory = None,
            cx,
        );
        let prefix_own = settings.branch_prefix.is_some().then(|| {
            self.field_cell(
                view,
                "project-branch-prefix",
                Some(t!("worktrees-prefix-none")),
                |it| it.branch_prefix.clone().unwrap_or_default(),
                |it, text| it.branch_prefix = Some(text.to_owned()),
                window,
                cx,
            )
        });
        let global_prefix = defaults.branch_prefix.clone();
        let prefix = self.override_row(
            OverrideRow {
                id: "project-branch-prefix",
                label: t!("project-branch-prefix"),
                info: t!("project-branch-prefix-info"),
                global: if defaults.branch_prefix.trim().is_empty() {
                    t!("worktrees-prefix-none")
                } else {
                    defaults.branch_prefix.clone()
                },
                own: prefix_own,
                caption: Some(prefix_caption(self.project, &defaults, home.as_deref())),
            },
            move |settings| settings.branch_prefix = Some(global_prefix.clone()),
            |settings| settings.branch_prefix = None,
            cx,
        );
        let default_branch = crate::git_state::default_branch_of(self.project.folder(), cx);
        let branch_caption =
            default_branch_caption(default_branch.map(|it| it.short_name.as_str()));
        let detected = default_branch.map(|it| it.name_without_remote.clone());
        let branch_own = settings.default_branch.is_some().then(|| {
            self.field_cell(
                view,
                "project-default-branch",
                Some("main".to_owned()),
                |it| it.default_branch.clone().unwrap_or_default(),
                |it, text| it.default_branch = Some(text.to_owned()),
                window,
                cx,
            )
        });
        let seed_branch = detected.clone().unwrap_or_default();
        let branch = self.override_row(
            OverrideRow {
                id: "project-default-branch",
                label: t!("project-default-branch"),
                info: t!("project-default-branch-info"),
                global: detected.map_or_else(
                    || t!("inherited-detecting"),
                    |branch| t!("inherited-detected", branch = branch),
                ),
                own: branch_own,
                caption: Some(branch_caption),
            },
            move |settings| settings.default_branch = Some(seed_branch.clone()),
            |settings| settings.default_branch = None,
            cx,
        );
        let has_agent = has_agent(self.workspace, settings);
        let global_sends = self.workspace.sends_conflicts_to_preferred_agent;
        let conflicts = self.override_row(
            OverrideRow {
                id: "project-send-conflicts",
                label: t!("worktrees-send-conflicts"),
                info: t!("project-send-conflicts-info"),
                global: on_off(global_sends),
                own: settings.sends_conflicts_to_preferred_agent.map(|is_on| {
                    self.switch_cell(
                        "project-send-conflicts",
                        t!("worktrees-send-conflicts"),
                        is_on && has_agent,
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

    /// A hook or list of paths: a monospaced box of several lines, written as typed.
    #[allow(clippy::too_many_arguments)]
    fn script_row(
        &self,
        view: &mut SettingsView,
        id: &'static str,
        label: String,
        info: String,
        read: fn(&ProjectSettings) -> String,
        write: fn(&mut ProjectSettings, &str),
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> FormRow {
        let project = self.id();
        let read_from = project.clone();
        let field = view.field(
            id,
            move |cx| read(&project_settings(&read_from, cx)),
            None,
            true,
            Rc::new(move |text, cx| write_project(&project, |settings| write(settings, text), cx)),
            window,
            cx,
        );
        FormRow::Row(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .py(px(4.0))
                .child(label_with_info(
                    id,
                    label.into(),
                    Some(info.into()),
                    self.colors,
                ))
                .child(
                    div()
                        .p(px(6.0))
                        .rounded(px(5.0))
                        .bg(self.colors.field)
                        .border(px(1.0))
                        .border_color(self.colors.outline)
                        .font_family(MONOSPACED_FAMILY)
                        .text_size(px(super::form::CONTROL_TEXT_SIZE))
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
        let file = ".multishell.json";
        let rows = vec![
            self.script_row(
                view,
                "hooks-pre-create",
                t!("hooks-pre-create"),
                t!("hooks-pre-create-info"),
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
                let copied = format!("${name}");
                FormRow::Row(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .font_family(MONOSPACED_FAMILY)
                                .text_size(px(super::form::CONTROL_TEXT_SIZE))
                                .child(name),
                        )
                        .child(
                            symbol_button(
                                SharedString::from(format!("copy-{name}")),
                                Icon::Copy,
                                t!("action-copy-value", value = copied.clone()),
                                colors,
                            )
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                    copied.clone(),
                                ))
                            }),
                        )
                        .child(div().flex_1())
                        .child(
                            div()
                                .text_size(px(super::form::ROW_TEXT_SIZE))
                                .text_color(colors.secondary_text)
                                .child(hook_variable_meaning(*variable)),
                        )
                        .into_any_element(),
                )
            })
            .collect();
        vec![group(Some(t!("hooks-environment").into()), rows, colors)]
    }

    fn terminal(&self, view: &mut SettingsView, cx: &mut Context<SettingsView>) -> Vec<AnyElement> {
        let settings = self.settings();
        let found = view.shells.clone();
        let global_shell = self
            .workspace
            .preferred_shell_id
            .clone()
            .filter(|it| it != LOGIN_SHELL_ID);
        let global_title = shell_options(global_shell.as_deref(), &found)
            .into_iter()
            .find(|(_, id)| *id == global_shell)
            .map(|(label, _)| label)
            .unwrap_or_default();
        let own_shell = settings
            .preferred_shell_id
            .clone()
            .map(|it| if it == LOGIN_SHELL_ID { None } else { Some(it) });
        let shell = self.override_row(
            OverrideRow {
                id: "project-default-shell",
                label: t!("project-default-shell"),
                info: t!("project-default-shell-info"),
                global: global_title,
                own: own_shell.map(|chosen| {
                    let options = shell_options(chosen.as_deref(), &found);
                    self.pop_up_cell(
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
                    )
                }),
                caption: None,
            },
            {
                let seed = self.workspace.preferred_shell_id.clone();
                move |settings| {
                    settings.preferred_shell_id =
                        Some(seed.clone().unwrap_or_else(|| LOGIN_SHELL_ID.to_owned()))
                }
            },
            |settings| settings.preferred_shell_id = None,
            cx,
        );
        let select = self.bool_row(
            "project-open-on-select",
            t!("terminal-open-on-select"),
            t!("project-open-on-select-info"),
            self.workspace.opens_terminal_on_select,
            settings.opens_terminal_on_select,
            |settings, value| settings.opens_terminal_on_select = value,
            true,
            cx,
        );
        let create = self.bool_row(
            "project-open-on-create",
            t!("terminal-open-on-create"),
            t!("project-open-on-create-info"),
            self.workspace.opens_terminal_on_create,
            settings.opens_terminal_on_create,
            |settings, value| settings.opens_terminal_on_create = value,
            true,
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
        global: bool,
        own: Option<bool>,
        set: fn(&mut ProjectSettings, Option<bool>),
        is_enabled: bool,
        cx: &Context<SettingsView>,
    ) -> FormRow {
        self.override_row(
            OverrideRow {
                id,
                label: label.clone(),
                info,
                global: on_off(global),
                own: own.map(|is_on| {
                    self.switch_cell(
                        id,
                        label,
                        is_on && is_enabled,
                        is_enabled,
                        move |is_on, settings| set(settings, Some(is_on)),
                    )
                }),
                caption: None,
            },
            move |settings| set(settings, Some(global)),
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
        let installed: Vec<String> = known_agents(self.project.host.as_deref(), cx)
            .map(|it| it.installed.clone())
            .unwrap_or_default();
        let is_installed = |id: &str| installed.iter().any(|it| it == id);
        let global_agent = self.workspace.preferred_agent_id.clone();
        let global_title = global_agent
            .as_deref()
            .map_or_else(|| t!("option-none"), agent_display_name);
        let mut options: Vec<(String, String)> = agent_options(is_installed)
            .into_iter()
            .map(|(label, id)| (label, id.unwrap_or_else(|| NONE_ID.to_owned())))
            .collect();
        if let Some((label, _)) = options.first_mut() {
            *label = t!("option-none");
        }
        let agent = self.override_row(
            OverrideRow {
                id: "project-preferred-agent",
                label: t!("project-preferred-agent"),
                info: t!("project-preferred-agent-info", keys = String::new()),
                global: global_title,
                own: settings.preferred_agent_id.clone().map(|chosen| {
                    self.pop_up_cell(
                        view,
                        "project-preferred-agent",
                        t!("project-preferred-agent"),
                        options,
                        chosen,
                        |id, settings| {
                            settings.preferred_agent_id = Some(id);
                        },
                        cx,
                    )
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
        let agent_id = multishell_core::shared::agents::effective_id(
            self.workspace.preferred_agent_id.as_deref(),
            settings.preferred_agent_id.as_deref(),
        )
        .map(str::to_owned);
        let global_flags = agent_id
            .as_ref()
            .and_then(|id| self.workspace.agent_flags.get(id).cloned())
            .unwrap_or_default();
        let flags_own = settings.agent_flags.is_some().then(|| {
            self.field_cell(
                view,
                "project-flags",
                Some(t!("agents-flags-none")),
                |it| it.agent_flags.clone().unwrap_or_default(),
                |it, text| it.agent_flags = Some(text.to_owned()),
                window,
                cx,
            )
        });
        let seed_flags = global_flags.clone();
        let flags = self.override_row(
            OverrideRow {
                id: "project-flags",
                label: t!("project-flags"),
                info: t!("project-flags-info"),
                global: if global_flags.trim().is_empty() {
                    t!("agents-flags-none")
                } else {
                    global_flags
                },
                own: flags_own,
                caption: None,
            },
            move |settings| settings.agent_flags = Some(seed_flags.clone()),
            |settings| settings.agent_flags = None,
            cx,
        );
        let has_agent = agent_id.is_some();
        let tab = self.bool_row(
            "project-auto-start-tab",
            t!("agents-auto-start-tab"),
            t!("project-auto-start-tab-info"),
            self.workspace.auto_starts_agent,
            settings.auto_starts_agent,
            |settings, value| settings.auto_starts_agent = value,
            has_agent,
            cx,
        );
        let create = self.bool_row(
            "project-auto-start-create",
            t!("agents-auto-start-create"),
            t!("project-auto-start-create-info"),
            self.workspace.auto_starts_agent_on_create,
            settings.auto_starts_agent_on_create,
            |settings, value| settings.auto_starts_agent_on_create = value,
            has_agent,
            cx,
        );
        vec![self.table(
            t!("agents-section-preferred"),
            vec![agent, flags, tab, create],
        )]
    }

    fn actions(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let colors = self.colors;
        let heading = |text: String| {
            div()
                .text_size(px(SMALL_TEXT_SIZE))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(colors.secondary_text)
                .child(text)
                .into_any_element()
        };
        let mut rows: Vec<FormRow> = vec![FormRow::Row(action_columns(
            heading(t!("actions-added-here")),
            heading(t!("actions-column-command")),
            vec![heading(t!("actions-column-keys"))],
        ))];
        let actions = self.settings().actions.clone();
        if actions.is_empty() {
            rows.push(FormRow::Caption(t!("actions-empty").into()));
        }
        let drag = view.action_drag.filter(|_| cx.has_active_drag());
        let order: Vec<Uuid> = actions.iter().map(|it| it.row).collect();
        let line = drag
            .and_then(|drag| drag.destination(&order))
            .map(|(drop, _)| drop);
        for (index, action) in actions.iter().enumerate() {
            let place = RowPlace {
                index,
                is_dragged: drag.is_some_and(|it| it.dragged == action.row),
                line_after: line.filter(|it| it.row == index).map(|it| it.is_after),
            };
            rows.push(self.action_row(view, action, place, window, cx));
        }
        let project = self.id();
        let add = text_button("actions-add", t!("actions-add"), false, true, colors)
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
        vec![group(None, rows, colors)]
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
                move |text, cx| {
                    let mut settings = project_settings(&project, cx);
                    match settings.rename_action(row, text) {
                        Some(stored) => {
                            write_store(|store| store.set_project_settings(&project, settings), cx);
                            stored
                        }
                        None => settings
                            .actions
                            .iter()
                            .find(|it| it.row == row)
                            .map(|it| it.name.clone())
                            .unwrap_or_default(),
                    }
                }
            }),
            window,
            cx,
        );
        let command_text = action.command.clone();
        let command = view.field(
            &format!("action-command-{row}"),
            move |_| command_text,
            Some(t!("actions-command")),
            false,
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
            .on_click(move |_, _, cx| {
                write_project(&removed, |settings| settings.remove_action(row), cx);
            })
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
            .child(field_box(&name, false, true, colors))
            .into_any_element();
        let columns = action_columns(
            name_cell,
            field_box(&command, true, true, colors).into_any_element(),
            keys,
        );
        let moved = project.clone();
        FormRow::Row(
            action_drag::drop_target(columns, place.is_dragged)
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

    fn integrations(&self, view: &mut SettingsView) -> Vec<AnyElement> {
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
            view.switch_row(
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
            )
        })
        .map(|row| group(None, vec![row], self.colors))
        .collect()
    }
}

fn on_off(is_on: bool) -> String {
    if is_on {
        t!("inherited-on")
    } else {
        t!("inherited-off")
    }
}

/// The Actions page's three columns at one width for its heading and every
/// row: the name, the command taking what is left, and the keys.
fn action_columns(name: AnyElement, command: AnyElement, keys: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ACTION_COLUMN_SPACING))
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
    multishell_core::shared::agents::effective_id(
        workspace.preferred_agent_id.as_deref(),
        settings.preferred_agent_id.as_deref(),
    )
    .is_some()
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
    let remove = t!("project-removal-remove");
    let cancel = t!("action-cancel");
    let answer = window.prompt(
        PromptLevel::Warning,
        &t!("project-removal-title", name = name.to_owned()),
        Some(&crate::projects::removal_message(closed_terminals)),
        &[remove.as_str(), cancel.as_str()],
        cx,
    );
    let id = id.clone();
    cx.spawn(async move |cx| {
        if answer.await == Ok(0) {
            cx.update(|cx| {
                crate::projects::remove_project(&id, cx);
                super::close(cx);
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widgets() -> (Project, WorktreeSettings) {
        let mut project = Project::new(Path::new("/home/dev/widgets"));
        project.settings.branch_prefix = Some("kp/".to_owned());
        let defaults = WorktreeSettings {
            worktree_directory: "~/trees/{project}".to_owned(),
            branch_prefix: String::new(),
        };
        (project, defaults)
    }

    #[test]
    fn the_path_caption_resolves_the_folder_with_the_home_abbreviated() {
        let (project, defaults) = widgets();
        let caption = container_caption(&project, &defaults, Some(Path::new("/home/dev")));
        assert_eq!(caption, t!("project-resolves-to", path = "~/trees/widgets"));
    }

    #[test]
    fn the_prefix_caption_names_the_branch_and_the_folder_it_would_go_in() {
        let (project, defaults) = widgets();
        let caption = prefix_caption(&project, &defaults, Some(Path::new("/home/dev")));
        let expected = t!(
            "project-prefix-example",
            typed = "tabs",
            branch = "kp/tabs",
            path = "~/trees/widgets/kp-tabs"
        );
        assert_eq!(caption, expected);
    }

    #[test]
    fn the_default_branch_caption_waits_for_git_then_names_the_branch() {
        assert_eq!(
            default_branch_caption(None),
            t!("project-merge-base-finding")
        );
        assert_eq!(
            default_branch_caption(Some("origin/main")),
            t!("project-merges-measured", branch = "origin/main")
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
