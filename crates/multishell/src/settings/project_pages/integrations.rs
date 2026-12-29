//! A project's Integrations page: the services its rows and pages read.

use gpui::{AnyElement, App};
use multishell_core::model::settings::ServiceIntegration;
use multishell_ui::components::settings_style::form::{FormRow, group};

use super::ProjectPage;
use crate::services;
use crate::settings::host_tools::{has_git, known_service_tool, service_tool_caption};
use crate::settings::page_rows::{SwitchSetting, switch_row};
use crate::words::t;
use crate::workspace_state::change_project_settings;

impl ProjectPage<'_> {
    pub(super) fn integrations(&self, cx: &App) -> Vec<AnyElement> {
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
            let switch = switch_row(
                SwitchSetting {
                    id,
                    label,
                    info,
                    is_on: self.settings().enables(integration),
                    is_enabled: true,
                    write: move |is_on, cx| {
                        change_project_settings(
                            &project,
                            |settings| settings.set_integration(integration, is_on),
                            cx,
                        );
                    },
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
