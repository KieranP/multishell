//! Each project's `.multishell.json` as its host last read it, the settings it
//! gives, and the question of trusting it. See docs/design/settings/values-and-trust.md.

mod export;
mod trust_question;
mod trust_sheet;

use std::collections::HashMap;

use gpui::{App, AsyncApp, Global};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::{
    FileActions, ProjectSettings, RowSettings, SharedProjectSettings,
};
use multishell_daemon::{Client, ClientError, SharedSettingsReading};

use crate::app::log_error;
use crate::unlisted::forget_gone;
use crate::words::t;
use crate::workspace_state::{change_project_settings, listed_project, saved_workspace};
pub(crate) use export::export;
pub(crate) use trust_question::TrustQuestion;
pub(crate) use trust_sheet::{KEY_CONTEXT, TrustSheet, TrustSheetEvent, shortcuts};

/// The file as last read, what it may not name on disk already dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
enum SharedFile {
    Absent,
    Settings(Box<SharedProjectSettings>),
    /// It may hide a hook with a veto unless its host last read it as giving nothing.
    Unreadable {
        problem: String,
        may_hide_settings: bool,
    },
}

impl SharedFile {
    fn of(reading: SharedSettingsReading, last: Option<&SharedFile>) -> SharedFile {
        match reading {
            SharedSettingsReading::NoFile => SharedFile::Absent,
            SharedSettingsReading::Unreadable { reason } => SharedFile::Unreadable {
                problem: unreadable_problem(reason),
                may_hide_settings: last.is_none_or(SharedFile::may_hold_settings),
            },
            SharedSettingsReading::File {
                text,
                confined_paths,
            } => match SharedProjectSettings::from_file_bytes(text.as_bytes()) {
                Ok(settings) => {
                    SharedFile::Settings(Box::new(settings.with_confined_paths(confined_paths)))
                }
                Err(error) => SharedFile::Unreadable {
                    problem: unreadable_problem(error.to_string()),
                    may_hide_settings: false,
                },
            },
        }
    }

    fn may_hold_settings(&self) -> bool {
        match self {
            SharedFile::Absent => false,
            SharedFile::Settings(_) => true,
            SharedFile::Unreadable {
                may_hide_settings, ..
            } => *may_hide_settings,
        }
    }

    /// One that will not read gives nothing, as no file does.
    fn settings(&self) -> Option<&SharedProjectSettings> {
        match self {
            SharedFile::Settings(shared) => Some(shared),
            SharedFile::Absent | SharedFile::Unreadable { .. } => None,
        }
    }
}

fn unreadable_problem(error: String) -> String {
    t!(
        "error-shared-settings-unreadable",
        file = SharedProjectSettings::FILE_NAME,
        error = error
    )
}

#[derive(Default)]
pub(crate) struct SharedSettings {
    files: HashMap<ProjectId, SharedFile>,
    /// The project the window is to ask about next, once its file is read.
    to_ask_about: Option<ProjectId>,
    /// Each project being exported, and whether it was asked for again since.
    exports: HashMap<ProjectId, bool>,
}

impl Global for SharedSettings {}

/// The project with the settings in force: its file's, as last read, under the
/// user's own. For reading only, or the file's values become the user's.
pub(crate) fn project_in_force(project: &Project, cx: &App) -> Project {
    layered(
        project,
        last_reading(project.id(), cx).and_then(SharedFile::settings),
    )
}

/// What the project's rows draw by, from the same reading and as fresh.
pub(crate) fn row_settings_in_force<'a>(project: &'a Project, cx: &'a App) -> RowSettings<'a> {
    let file = last_reading(project.id(), cx).and_then(SharedFile::settings);
    project.settings.row_settings(file)
}

fn layered(project: &Project, shared: Option<&SharedProjectSettings>) -> Project {
    let mut in_force = project.clone();
    in_force.settings = project.settings.layered(shared);
    in_force
}

/// A project read for a create or a removal to act on.
pub(crate) struct ProjectJustRead {
    pub(crate) in_force: Project,
    /// The user's own, to tell which of the values in force are the file's.
    pub(crate) own: ProjectSettings,
}

#[derive(Debug)]
pub(crate) enum ProjectNotRead {
    ProjectGone,
    /// Nothing may go on without the file: it could hold a hook with a veto.
    FileUnread {
        problem: String,
    },
}

/// By the file as the host's disk has it now and the answers saved now, as the
/// last reading can be older than either.
pub(crate) async fn read_project_now(
    project: &ProjectId,
    client: &Client,
    cx: &mut AsyncApp,
) -> Result<ProjectJustRead, ProjectNotRead> {
    let reading = client.read_shared_settings(project.to_path_buf()).await;
    cx.update(|cx| {
        let found = listed_project(project, cx).ok_or(ProjectNotRead::ProjectGone)?;
        let file = file_to_act_on(reading, last_reading(project, cx))
            .map_err(|problem| ProjectNotRead::FileUnread { problem })?;
        let read = ProjectJustRead {
            in_force: layered(found, file.settings()),
            own: found.settings.clone(),
        };
        hear_file(project.clone(), file, cx);
        cx.refresh_windows();
        Ok(read)
    })
}

/// The problem where the file could not be read and what it last gave, or
/// might have, would be lost. One last found absent or unreadable gave nothing.
fn file_to_act_on(
    reading: Result<SharedSettingsReading, ClientError>,
    last: Option<&SharedFile>,
) -> Result<SharedFile, String> {
    match (reading, last) {
        (Err(error), Some(SharedFile::Absent)) => {
            log_error("reading a project's shared settings", &error);
            Ok(SharedFile::Absent)
        }
        (Err(error), _) => Err(unreadable_problem(error.to_string())),
        (Ok(reading), last) => match SharedFile::of(reading, last) {
            SharedFile::Unreadable {
                problem,
                may_hide_settings: true,
            } => Err(problem),
            file => Ok(file),
        },
    }
}

fn last_reading<'a>(project: &ProjectId, cx: &'a App) -> Option<&'a SharedFile> {
    cx.try_global::<SharedSettings>()?.files.get(project)
}

pub(crate) fn hear_reading(project: ProjectId, reading: SharedSettingsReading, cx: &mut App) {
    let file = SharedFile::of(reading, last_reading(&project, cx));
    hear_file(project, file, cx);
}

/// A first read asks nothing, or a launch would open with a question for a
/// project nobody turned to; one that changed under the selected project does.
fn hear_file(project: ProjectId, file: SharedFile, cx: &mut App) {
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    let Some(name) = workspace.project(&project).map(|it| it.name()) else {
        return;
    };
    let is_selected = selected_project(cx) == Some(&project);
    let last = last_reading(&project, cx);
    if last == Some(&file) {
        return;
    }
    let is_first_read = last.is_none();
    if let SharedFile::Unreadable { problem, .. } = &file {
        log_error(&name, problem);
    }
    let state = cx.default_global::<SharedSettings>();
    state.files.insert(project.clone(), file);
    if is_selected && !is_first_read {
        state.to_ask_about = Some(project);
    }
}

/// The user turned to a worktree, now the selected one. Not called where a
/// create or a launch selects one.
pub(crate) fn turned_to_selected_worktree(cx: &mut App) {
    if let Some(project) = selected_project(cx).cloned() {
        cx.default_global::<SharedSettings>().to_ask_about = Some(project);
    }
}

/// Taken once its file is read, whether or not the window can then ask; none
/// where the selection has moved to another project since.
pub(crate) fn take_project_to_ask_about(cx: &mut App) -> Option<ProjectId> {
    let state = cx.try_global::<SharedSettings>()?;
    let project = state.to_ask_about.clone()?;
    if !state.files.contains_key(&project) {
        return None;
    }
    cx.global_mut::<SharedSettings>().to_ask_about = None;
    (selected_project(cx) == Some(&project)).then_some(project)
}

/// The question the project's file raises now; `None` where it asks for
/// nothing or the user has answered about these bytes.
pub(crate) fn trust_question_about(project: &ProjectId, cx: &App) -> Option<TrustQuestion> {
    let shared = last_reading(project, cx)?.settings()?;
    TrustQuestion::about(listed_project(project, cx)?, shared)
}

/// What the file says, trusted or not, as last read; none where it gave none.
pub(crate) fn settings_in_file<'a>(
    project: &ProjectId,
    cx: &'a App,
) -> Option<&'a SharedProjectSettings> {
    last_reading(project, cx)?.settings()
}

/// For the Actions page's edits, which must not free keys the file may hold.
pub(crate) fn file_actions<'a>(project: &ProjectId, cx: &'a App) -> FileActions<'a> {
    match last_reading(project, cx) {
        None | Some(SharedFile::Unreadable { .. }) => FileActions::Unknown,
        Some(file) => FileActions::Known(file.settings()),
    }
}

/// Why the file could not be read, for the pages that show what it holds.
pub(crate) fn problem_with_file<'a>(project: &ProjectId, cx: &'a App) -> Option<&'a str> {
    match last_reading(project, cx)? {
        SharedFile::Unreadable { problem, .. } => Some(problem),
        SharedFile::Absent | SharedFile::Settings(_) => None,
    }
}

pub(crate) fn record_answer(question: &TrustQuestion, is_trusted: bool, cx: &mut App) {
    record_trust_decision(&question.project, &question.digest, is_trusted, cx);
}

/// `digest` is of the bytes the user was shown, which the file may have left.
pub(crate) fn record_trust_decision(
    project: &ProjectId,
    digest: &str,
    is_trusted: bool,
    cx: &mut App,
) {
    let record =
        |settings: &mut ProjectSettings| settings.record_trust_decision(digest, is_trusted);
    change_project_settings(project, record, cx);
}

pub(crate) fn forget_projects_but(is_listed: impl Fn(&ProjectId) -> bool, cx: &mut App) {
    forget_gone(
        |settings: &SharedSettings| !settings.files.keys().all(&is_listed),
        |settings| settings.files.retain(|project, _| is_listed(project)),
        cx,
    );
}

fn selected_project(cx: &App) -> Option<&ProjectId> {
    Some(&saved_workspace(cx)?.selected_worktree()?.project_id)
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use multishell_daemon::RequestFailure;

    use super::*;
    use crate::workspace_state::{change, empty_store_for_test, set_store_for_test};

    fn settings() -> SharedFile {
        SharedFile::of(
            SharedSettingsReading::File {
                text: r#"{ "preDeleteHook": "exit 1" }"#.to_owned(),
                confined_paths: Default::default(),
            },
            None,
        )
    }

    fn broken() -> SharedFile {
        SharedFile::of(
            SharedSettingsReading::File {
                text: "{".to_owned(),
                confined_paths: Default::default(),
            },
            None,
        )
    }

    fn failed() -> Result<SharedSettingsReading, ClientError> {
        Err(RequestFailure::LaunchFailed("out of threads".to_owned()).into())
    }

    fn denied() -> Result<SharedSettingsReading, ClientError> {
        Ok(SharedSettingsReading::Unreadable {
            reason: "Permission denied".to_owned(),
        })
    }

    #[test]
    fn a_projects_rows_draw_by_its_file_and_its_own_settings_as_each_changes() {
        let (_folder, mut store) = empty_store_for_test();
        let id = ProjectId::new("/repos/acme");
        store.add_project(&id, None);
        let cx = TestAppContext::single();
        cx.update(|cx| set_store_for_test(store, cx));
        let hear = |glyph: &str| {
            let reading = SharedSettingsReading::File {
                text: format!(r#"{{ "iconGlyph": "{glyph}", "showsActiveWorktreesFirst": true }}"#),
                confined_paths: Default::default(),
            };
            cx.update(|cx| hear_reading(id.clone(), reading, cx));
        };
        let drawn = || {
            cx.update(|cx| {
                let project = saved_workspace(cx).unwrap().project(&id).unwrap();
                let row = row_settings_in_force(project, cx);
                let glyph = row.icon_glyph.map(str::to_owned);
                (glyph, row.shows_active_worktrees_first)
            })
        };
        assert_eq!(drawn(), (None, None));

        hear("star");
        assert_eq!(drawn(), (Some("star".to_owned()), Some(true)));
        hear("bolt");
        assert_eq!(drawn(), (Some("bolt".to_owned()), Some(true)));

        let mut own = ProjectSettings::default();
        own.icon_glyph = Some("hammer".to_owned());
        own.shows_active_worktrees_first = Some(false);
        cx.update(|cx| change(cx, |store| store.set_project_settings(&id, own)));
        assert_eq!(drawn(), (Some("hammer".to_owned()), Some(false)));
    }

    #[test]
    fn a_request_that_failed_stops_what_needs_the_file_unless_there_was_none() {
        for last in [None, Some(settings()), Some(broken())] {
            let problem = file_to_act_on(failed(), last.as_ref()).unwrap_err();
            assert!(problem.contains("out of threads"), "{last:?}: {problem}");
        }

        let file = file_to_act_on(failed(), Some(&SharedFile::Absent));

        assert_eq!(file, Ok(SharedFile::Absent));
    }

    #[test]
    fn a_file_its_host_cannot_read_stops_what_needs_it_only_where_it_was_not_known_to_give_nothing()
    {
        let heard_denied = SharedFile::of(denied().unwrap(), Some(&settings()));
        for last in [None, Some(settings()), Some(heard_denied)] {
            let problem = file_to_act_on(denied(), last.as_ref()).unwrap_err();
            assert!(problem.contains("Permission denied"), "{last:?}: {problem}");
        }

        for last in [SharedFile::Absent, broken()] {
            let file = file_to_act_on(denied(), Some(&last)).unwrap();
            assert_eq!(file.settings(), None);
        }
    }

    #[test]
    fn a_file_read_that_will_not_parse_gives_nothing_and_stops_nothing() {
        let reading = SharedSettingsReading::File {
            text: "{".to_owned(),
            confined_paths: Default::default(),
        };

        let file = file_to_act_on(Ok(reading), Some(&settings())).unwrap();

        assert_eq!(file.settings(), None);
    }
}
