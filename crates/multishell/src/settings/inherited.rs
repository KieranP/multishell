//! What a project follows where it has no value of its own: its repository's
//! file, else the global, and which. See docs/design/settings/values-and-trust.md.

use std::path::Path;

use gpui::{AnyElement, Context, Role, SharedString, div, prelude::*, px};
use multishell_core::model::project::Project;
use multishell_core::model::settings::{SharedProjectSettings, WorktreeSettings};
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::screen_reader::{ScreenReaderText, read_text};
use multishell_ui::components::settings_style::colors::SettingsColors;
use multishell_ui::components::settings_style::controls::CONTROL_RADIUS;
use multishell_ui::components::settings_style::two_line_text::TwoLineText;
use multishell_ui::components::tooltip::WithTooltip;

use super::labels::section_title;
use super::location::{SettingsLocation, SettingsScope, SettingsSection};
use super::override_table::GLOBAL_COLUMN_WIDTH;
use super::window::SettingsView;
use crate::abbreviated_path::abbreviated_path;
use crate::words::t;
use crate::worktrees::planned_worktree;

const SOURCE_TEXT_SIZE: f32 = 10.0;
const SOURCE_GAP: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Inherited<T> {
    pub(super) value: T,
    pub(super) is_from_file: bool,
}

impl<T> Inherited<T> {
    /// `file` is what the file has in force: what a yes covers, only once given.
    pub(super) fn new(file: Option<T>, global: T) -> Inherited<T> {
        Inherited {
            is_from_file: file.is_some(),
            value: file.unwrap_or(global),
        }
    }

    pub(super) fn shown_as(&self, text: String) -> FollowedValue {
        FollowedValue {
            text,
            is_from_file: self.is_from_file,
            set_on: None,
        }
    }
}

impl Inherited<String> {
    pub(super) fn shown_or(&self, word_for_blank: String) -> FollowedValue {
        self.shown_as(match self.value.trim().is_empty() {
            true => word_for_blank,
            false => self.value.clone(),
        })
    }
}

impl Inherited<bool> {
    pub(super) fn shown(&self) -> FollowedValue {
        self.shown_as(on_off(self.value))
    }
}

pub(super) fn on_off(is_on: bool) -> String {
    match is_on {
        true => t!("inherited-on"),
        false => t!("inherited-off"),
    }
}

/// The Global column's cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FollowedValue {
    pub(super) text: String,
    is_from_file: bool,
    /// The All Projects page with the control that sets it.
    set_on: Option<SettingsSection>,
}

impl FollowedValue {
    /// One the repository's file cannot set.
    pub(super) fn global(text: String) -> FollowedValue {
        FollowedValue {
            text,
            is_from_file: false,
            set_on: None,
        }
    }

    pub(super) fn set_on(self, section: SettingsSection) -> FollowedValue {
        FollowedValue {
            set_on: Some(section),
            ..self
        }
    }

    /// Where a click on the value leads: nowhere for the file's, which no page sets.
    fn opens(&self) -> Option<SettingsSection> {
        self.set_on.filter(|_| !self.is_from_file)
    }

    /// For a source other than the one the column is titled for.
    fn source(&self) -> Option<String> {
        self.is_from_file.then(|| {
            t!(
                "inherited-from-file",
                file = SharedProjectSettings::FILE_NAME
            )
        })
    }

    pub(super) fn cell(
        self,
        row: &'static str,
        colors: SettingsColors,
        cx: &Context<SettingsView>,
    ) -> AnyElement {
        let source = self.source();
        let value = match self.opens() {
            Some(section) => link_to_global(row, self.text, section, colors, cx),
            None => div()
                .id("global-value")
                .reads_as(self.text.clone())
                .text_color(colors.secondary_text)
                .child(in_global_column(self.text))
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(SOURCE_GAP))
            .child(value)
            .children(source.map(|source| {
                read_text("global-source", source)
                    .truncate()
                    .text_size(px(SOURCE_TEXT_SIZE))
                    .text_color(colors.faint_text)
            }))
            .into_any_element()
    }
}

fn in_global_column(text: String) -> TwoLineText {
    TwoLineText {
        text: text.into(),
        width: px(GLOBAL_COLUMN_WIDTH),
    }
}

fn link_to_global(
    row: &'static str,
    text: String,
    section: SettingsSection,
    colors: SettingsColors,
    cx: &Context<SettingsView>,
) -> AnyElement {
    let help = t!("project-open-global", page = section_title(section));
    let id = format!("{row}-open-global");
    let selector = id.clone();
    div()
        .flex()
        .child(
            div()
                .id(SharedString::from(id))
                .debug_selector(move || selector)
                .role(Role::Button)
                .aria_label(text.clone())
                .aria_description(help.clone())
                .min_w_0()
                .text_color(colors.secondary_text)
                .hover(|link| link.text_color(colors.accent).underline())
                .with_tooltip(help)
                .reached_by_tab(CONTROL_RADIUS)
                .on_click(cx.listener(move |view, _, window, cx| {
                    let location = SettingsLocation {
                        scope: SettingsScope::AllProjects,
                        section,
                    };
                    view.show_unfiltered(location, window, cx);
                }))
                .child(in_global_column(text)),
        )
        .into_any_element()
}

/// Where the project's worktrees go, naming the file where it chose that.
/// `in_force` has the settings in force, whatever the row shows.
pub(super) fn container_caption(
    in_force: &Project,
    is_from_file: bool,
    defaults: &WorktreeSettings,
    home: Option<&Path>,
) -> String {
    let settings = in_force.settings.effective_worktree_settings(defaults);
    let container = settings.worktree_container(&in_force.name(), in_force.folder(), home);
    let path = abbreviated_path(&container, home);
    match is_from_file {
        true => t!(
            "project-resolves-to-from-file",
            path = path,
            file = SharedProjectSettings::FILE_NAME
        ),
        false => t!("project-resolves-to", path = path),
    }
}

/// What a typed branch would be named and where it would go, naming the file
/// where the prefix is its.
pub(super) fn prefix_caption(
    in_force: &Project,
    is_from_file: bool,
    defaults: &WorktreeSettings,
    home: Option<&Path>,
) -> String {
    let typed = t!("worktrees-example-branch-name");
    let (branch, folder) = planned_worktree(in_force, defaults, &typed, true, home);
    let path = abbreviated_path(&folder, home);
    match is_from_file {
        true => t!(
            "project-prefix-example-from-file",
            typed = typed,
            branch = branch,
            path = path,
            file = SharedProjectSettings::FILE_NAME
        ),
        false => t!(
            "project-prefix-example",
            typed = typed,
            branch = branch,
            path = path
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Option<&str> = Some("/home/dev");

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
    fn the_path_caption_resolves_the_folder_and_names_the_file_where_it_chose_it() {
        let (project, defaults) = widgets();
        let home = HOME.map(Path::new);

        assert_eq!(
            container_caption(&project, false, &defaults, home),
            "Resolves to ~/trees/widgets."
        );
        assert_eq!(
            container_caption(&project, true, &defaults, home),
            "Resolves to ~/trees/widgets, from .multishell.json."
        );
    }

    #[test]
    fn the_prefix_caption_names_the_branch_its_folder_and_the_file_the_prefix_is_from() {
        let (project, defaults) = widgets();
        let home = HOME.map(Path::new);

        let own = prefix_caption(&project, false, &defaults, home);
        assert_eq!(
            own,
            "A branch typed as \"tabs\" is named kp/tabs and goes to ~/trees/widgets/kp-tabs."
        );
        assert_eq!(
            prefix_caption(&project, true, &defaults, home),
            format!("{own} The prefix comes from .multishell.json.")
        );
    }

    #[test]
    fn a_value_is_the_files_where_it_gives_one_and_the_globals_otherwise() {
        let from_file = Inherited::new(Some(false), true).shown();
        assert_eq!(from_file.text, "Off");
        assert_eq!(from_file.source().as_deref(), Some("From .multishell.json"));

        let global = Inherited::new(None, true).shown();
        assert_eq!((global.text.as_str(), global.source()), ("On", None));
    }

    #[test]
    fn a_value_leads_to_the_page_that_sets_it_unless_the_file_gave_it() {
        let opens = |file| {
            let shown = Inherited::new(file, true).shown();
            shown.set_on(SettingsSection::Terminal).opens()
        };
        assert_eq!(opens(None), Some(SettingsSection::Terminal));
        assert_eq!(opens(Some(false)), None);
        assert_eq!(FollowedValue::global("On".to_owned()).opens(), None);
    }

    #[test]
    fn a_blank_value_is_said_in_a_word_whoever_gave_it() {
        let blank = Inherited::new(Some(" ".to_owned()), "kp/".to_owned());

        let shown = blank.shown_or("None".to_owned());

        assert_eq!(shown.text, "None");
        assert!(shown.source().is_some());
    }
}
