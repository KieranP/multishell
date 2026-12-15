//! Each project's `.multishell.json` as its host last read it, the settings it
//! gives, and the question of trusting it. See Docs/design/settings.md.

mod trust_question;
mod trust_sheet;

use std::collections::HashMap;

use gpui::{App, AsyncApp, Global};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::model::settings::{ProjectSettings, SharedProjectSettings};
use multishell_daemon::{Client, SharedSettingsReading};

use crate::app::log_error;
use crate::words::t;
use crate::workspace_state::{change, saved_workspace};
pub(crate) use trust_question::TrustQuestion;
pub(crate) use trust_sheet::{KEY_CONTEXT, TrustSheet, TrustSheetEvent, shortcuts};

/// The file as last read, what it may not name on disk already dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
enum SharedFile {
    Absent,
    Settings(Box<SharedProjectSettings>),
    Unreadable { problem: String },
}

impl SharedFile {
    fn of(reading: SharedSettingsReading) -> SharedFile {
        let unreadable = |error: String| SharedFile::Unreadable {
            problem: t!(
                "error-shared-settings-unreadable",
                file = SharedProjectSettings::FILE_NAME,
                error = error
            ),
        };
        match reading {
            SharedSettingsReading::NoFile => SharedFile::Absent,
            SharedSettingsReading::Unreadable { reason } => unreadable(reason),
            SharedSettingsReading::File {
                text,
                confined_paths,
            } => match SharedProjectSettings::from_file_bytes(text.as_bytes()) {
                Ok(settings) => {
                    SharedFile::Settings(Box::new(settings.with_confined_paths(confined_paths)))
                }
                Err(error) => unreadable(error.to_string()),
            },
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

#[derive(Default)]
pub(crate) struct SharedSettings {
    files: HashMap<ProjectId, SharedFile>,
    /// The project the window is to ask about next, once its file is read.
    to_ask_about: Option<ProjectId>,
}

impl Global for SharedSettings {}

/// The project with the settings in force: its file's, as last read, under the
/// user's own. For reading only, or the file's values become the user's.
pub(crate) fn project_in_force(project: &Project, cx: &App) -> Project {
    let file = cx
        .try_global::<SharedSettings>()
        .and_then(|it| it.files.get(project.id()));
    layered(project, file.and_then(SharedFile::settings))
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

/// By the file as the host's disk has it now and the answers saved now, as the
/// last reading can be older than either. `None` where the project has gone.
pub(crate) async fn read_project_now(
    project: &ProjectId,
    client: &Client,
    cx: &mut AsyncApp,
) -> Option<ProjectJustRead> {
    let reading = client.read_shared_settings(project.clone()).await;
    cx.update(|cx| {
        let file = match reading {
            Ok(reading) => {
                hear_reading(project.clone(), reading.clone(), cx);
                cx.refresh_windows();
                SharedFile::of(reading)
            }
            Err(error) => {
                log_error("reading a project's shared settings", &error);
                SharedFile::Absent
            }
        };
        let found = saved_workspace(cx)?.project(project)?;
        Some(ProjectJustRead {
            in_force: layered(found, file.settings()),
            own: found.settings.clone(),
        })
    })
}

/// A first read asks nothing, or a launch would open with a question for a
/// project nobody turned to; one that changed under the selected project does.
pub(crate) fn hear_reading(project: ProjectId, reading: SharedSettingsReading, cx: &mut App) {
    let file = SharedFile::of(reading);
    let Some(workspace) = saved_workspace(cx) else {
        return;
    };
    let Some(name) = workspace.project(&project).map(|it| it.name()) else {
        return;
    };
    let is_selected = selected_project(cx) == Some(&project);
    let last = cx
        .try_global::<SharedSettings>()
        .and_then(|it| it.files.get(&project));
    if last == Some(&file) {
        return;
    }
    let is_first_read = last.is_none();
    if let SharedFile::Unreadable { problem } = &file {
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
    let file = cx.try_global::<SharedSettings>()?.files.get(project)?;
    let shared = file.settings()?;
    TrustQuestion::about(saved_workspace(cx)?.project(project)?, shared)
}

/// Stored against the bytes the question showed, not the file as it is now.
pub(crate) fn record_answer(question: &TrustQuestion, is_trusted: bool, cx: &mut App) {
    let Some(mut settings) = saved_workspace(cx)
        .and_then(|workspace| workspace.project(&question.project))
        .map(|project| project.settings.clone())
    else {
        return;
    };
    settings.record_trust_decision(&question.digest, is_trusted);
    change(cx, |store| {
        store.set_project_settings(&question.project, settings)
    });
}

pub(crate) fn forget_projects_but(is_kept: impl Fn(&ProjectId) -> bool, cx: &mut App) {
    let holds_a_gone_one = cx
        .try_global::<SharedSettings>()
        .is_some_and(|it| it.files.keys().any(|project| !is_kept(project)));
    if holds_a_gone_one {
        cx.global_mut::<SharedSettings>()
            .files
            .retain(|project, _| is_kept(project));
    }
}

fn selected_project(cx: &App) -> Option<&ProjectId> {
    Some(&saved_workspace(cx)?.selected_worktree()?.project_id)
}
