//! What heads a page of what `.multishell.json` may ask for: whether that is
//! trusted, and the button that changes the answer; docs/design/settings/window-and-pages.md.

use gpui::{AnyElement, App, SharedString, div, prelude::*, px};
use multishell_core::model::project::Project;
use multishell_core::model::settings::SharedProjectSettings;
use multishell_ui::components::screen_reader::read_text;
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::{SettingsButtonStyle, text_button};
use multishell_ui::components::settings_style::form::{
    FormRow, ROW_TEXT_SIZE, group, group_with_info,
};
use multishell_ui::components::spacer::spacer;

use super::location::SettingsSection;
use crate::shared_settings::{problem_with_file, record_trust_decision, settings_in_file};
use crate::words::t;

const BUTTON_GAP: f32 = 8.0;

/// Names only what its page takes from the file.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TrustLines {
    trusted: String,
    untrusted: String,
    info: String,
}

fn trust_lines(section: SettingsSection) -> Option<TrustLines> {
    let file = SharedProjectSettings::FILE_NAME;
    let hooks = |untrusted| TrustLines {
        trusted: t!("shared-settings-hooks-run"),
        untrusted,
        info: t!("shared-settings-hooks-info", file = file),
    };
    match section {
        SettingsSection::HooksCreate => Some(TrustLines {
            trusted: t!("shared-settings-create-run"),
            untrusted: t!("shared-settings-create-ignored"),
            info: t!("shared-settings-create-info", file = file),
        }),
        SettingsSection::HooksDelete => Some(hooks(t!("shared-settings-delete-ignored"))),
        SettingsSection::HooksEnvironment => Some(hooks(t!("shared-settings-environment-ignored"))),
        SettingsSection::Actions => Some(TrustLines {
            trusted: t!("shared-settings-actions-run"),
            untrusted: t!("shared-settings-actions-ignored"),
            info: t!("shared-settings-actions-info", file = file),
        }),
        _ => None,
    }
}

/// None for a page that takes nothing from the file or a file that asks for
/// nothing; the problem where it would not read.
pub(super) fn trust_card(
    project: &Project,
    section: SettingsSection,
    colors: SettingsColors,
    cx: &App,
) -> Option<AnyElement> {
    let lines = trust_lines(section)?;
    if let Some(problem) = problem_with_file(project.id(), cx) {
        let problem = FormRow::Caption(problem.to_owned().into());
        return Some(group(None, vec![problem], colors));
    }
    let shared = settings_in_file(project.id(), cx).filter(|it| it.asks_for_trust())?;
    let digest = shared.digest()?.to_owned();
    let is_trusted = project.settings.trusts_shared_settings(shared);
    let (line, label) = match is_trusted {
        true => (lines.trusted, t!("shared-settings-stop-trusting")),
        false => (lines.untrusted, t!("shared-settings-trust")),
    };
    let id = project.id().clone();
    // Named by the bytes, so a press on one file's button is no click where an
    // edit to it is drawn before the release.
    let button_id = SharedString::from(format!("shared-settings-trust-{digest}"));
    let button = text_button(button_id, label, SettingsButtonStyle::Plain, true, colors)
        .debug_selector(|| "shared-settings-trust".to_owned())
        .on_click(move |_, _, cx| record_trust_decision(&id, &digest, !is_trusted, cx));
    let row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(BUTTON_GAP))
        .text_size(px(ROW_TEXT_SIZE))
        .child(read_text("trust", line).min_w_0())
        .child(spacer(BUTTON_GAP))
        .child(button);
    let title = t!(
        "inherited-from-file",
        file = SharedProjectSettings::FILE_NAME
    );
    Some(group_with_info(
        "shared-settings-trust",
        title.into(),
        lines.info.into(),
        vec![FormRow::Row(row.into_any_element())],
        colors,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_page_that_takes_something_a_yes_covers_says_what_and_no_other_has_a_card() {
        let untrusted = |section| trust_lines(section).map(|it| it.untrusted);

        assert_eq!(
            untrusted(SettingsSection::HooksCreate).as_deref(),
            Some("Its hooks and file lists are shown in grey below and are not used.")
        );
        assert_eq!(
            untrusted(SettingsSection::HooksDelete).as_deref(),
            Some("Its hooks are shown in grey below and are not used.")
        );
        assert_eq!(
            untrusted(SettingsSection::HooksEnvironment).as_deref(),
            Some("Its hooks are not used until you trust them.")
        );
        assert_eq!(
            untrusted(SettingsSection::Actions).as_deref(),
            Some("Its actions are listed below and do not run.")
        );
        for section in [SettingsSection::General, SettingsSection::Worktrees] {
            assert_eq!(untrusted(section), None);
        }
    }
}
