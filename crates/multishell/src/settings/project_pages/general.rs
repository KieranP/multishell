//! A project's General page: its folder, its rows in the sidebar, its icon, and exporting or
//! removing it.

use gpui::{AnyElement, App, Context, Window, div, prelude::*, px};
use multishell_core::model::project::ProjectId;
use multishell_core::model::settings::{SharedProjectSettings, WorktreeSortOrder};
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::settings_style::controls::{
    SettingsButtonStyle, glyph_button, info_button, path_text, text_button,
};
use multishell_ui::components::settings_style::form::{
    FormRow, ROW_TEXT_SIZE, group, labelled_row,
};
use multishell_ui::icons::Icon;

use super::ProjectPage;
use super::override_rows::{PopUpOverride, SwitchOverride};
use crate::abbreviated_path::{abbreviated_path, local_home_for};
use crate::account_folders::home_directory;
use crate::dialogs::alerts::alert_where_asked;
use crate::projects::ask_to_remove;
use crate::settings::inherited::Inherited;
use crate::settings::page_rows::reveal_button;
use crate::settings::project_icon::icon_group;
use crate::settings::window::SettingsView;
use crate::shared_settings;
use crate::sidebar::order_name;
use crate::words::t;
use crate::workspace::open_workspace;

impl ProjectPage<'_> {
    pub(super) fn general(
        &self,
        view: &mut SettingsView,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) -> Vec<AnyElement> {
        let colors = self.colors;
        let folder = self.project.folder().to_path_buf();
        let home = home_directory();
        let shown = abbreviated_path(&folder, local_home_for(self.project, home.as_deref()));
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
        let sort = self.pop_up_row(
            view,
            PopUpOverride {
                id: "project-sort-worktrees",
                label: t!("project-sort-worktrees"),
                info: t!("project-sort-worktrees-info"),
                followed: order.shown_as(order_name(order.value)),
                seed: order.value,
                options: WorktreeSortOrder::ALL
                    .iter()
                    .copied()
                    .map(|it| (order_name(it), it))
                    .collect(),
                own: self.settings().worktree_sort_order,
                refresh_button_id: None,
                set: |settings, order| settings.worktree_sort_order = order,
            },
            cx,
        );
        let active_first = Inherited::new(
            self.file_in_force.shows_active_worktrees_first,
            self.workspace.shows_active_worktrees_first,
        );
        let active = self.switch_row(
            SwitchOverride {
                id: "project-active-first",
                label: t!("worktrees-active-first"),
                info: t!("project-active-first-info"),
                followed: active_first,
                set_on: None,
                own: self.settings().shows_active_worktrees_first,
                is_enabled: true,
                caption: None,
                set: |settings, value| settings.shows_active_worktrees_first = value,
            },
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
        let project = self.project.clone();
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
                        .on_click(move |_, window, cx| export(&id, window, cx)),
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
                        .on_click(move |_, window, cx| {
                            let panes = open_workspace(cx).map(|it| it.panes().clone());
                            ask_to_remove(&project, panes.as_ref(), window, cx);
                        }),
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
}

fn export(project: &ProjectId, window: &mut Window, cx: &mut App) {
    let project = project.clone();
    window
        .spawn(cx, async move |cx| {
            let Err(words) = shared_settings::export(project, cx).await else {
                return;
            };
            alert_where_asked(cx.window_handle(), &words, cx);
        })
        .detach();
}
