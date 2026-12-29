//! Settings' Export: the settings in force written over the project's file on its host.

use gpui::{App, AsyncApp};
use multishell_core::model::project::{Host, ProjectId};
use multishell_core::model::settings::SharedProjectSettings;
use multishell_daemon::{ClientError, SharedSettingsReading};

use super::{SharedSettings, hear_reading, record_trust_decision, unreadable_problem};
use crate::dialogs::alert_words::{
    AlertWords, connection_dropped, settings_not_exported, something_went_wrong,
};
use crate::dialogs::ask_failure::{client_or_away_alert, host_away_alert};
use crate::hosts::host_of_project;
use crate::words::t;
use crate::workspace_state::listed_project;

/// The settings in force written over the file as its host has it now; returns what to say where it
/// was left alone. One runs at a time, so the last asked for lands.
pub(crate) async fn export(project: ProjectId, cx: &mut AsyncApp) -> Result<(), AlertWords> {
    let is_running = cx.update(|cx| {
        let exports = &mut cx.default_global::<SharedSettings>().exports;
        let is_running = exports.contains_key(&project);
        exports.insert(project.clone(), is_running);
        is_running
    });
    if is_running {
        return Ok(());
    }
    loop {
        let outcome = export_once(project.clone(), cx).await;
        let is_asked_again = cx.update(|cx| {
            let exports = &mut cx.default_global::<SharedSettings>().exports;
            let is_asked_again = exports.remove(&project) == Some(true);
            if is_asked_again {
                exports.insert(project.clone(), false);
            }
            is_asked_again
        });
        if !is_asked_again {
            return outcome;
        }
    }
}

async fn export_once(project: ProjectId, cx: &mut AsyncApp) -> Result<(), AlertWords> {
    let Some(host) = cx.update(|cx| host_of_project(&project, cx).map(Host::to_host_name)) else {
        return Ok(());
    };
    let host = host.as_deref();
    let client = cx.update(|cx| client_or_away_alert(host, cx))?;
    let reading = client
        .read_shared_settings(project.to_path_buf())
        .await
        .map_err(|error| cx.update(|cx| read_failure(&error, host, cx)))?;
    let prepared = cx.update(|cx| {
        let prepared = text_to_export(&project, reading.clone(), cx);
        if prepared.is_err() {
            hear_reading(project.clone(), reading, cx);
            cx.refresh_windows();
        }
        prepared
    });
    let Some(text) = prepared? else {
        return Ok(());
    };
    let written = client
        .write_shared_settings(project.to_path_buf(), text)
        .await
        .map_err(|error| write_failure(&error, host))?;
    cx.update(|cx| {
        hear_reading(project, written, cx);
        cx.refresh_windows();
    });
    Ok(())
}

fn read_failure(error: &ClientError, host: Option<&str>, cx: &App) -> AlertWords {
    match (error, host) {
        (ClientError::Disconnected, Some(_)) => host_away_alert(host, cx),
        _ => something_went_wrong(unreadable_problem(error.to_string())),
    }
}

fn write_failure(error: &ClientError, host: Option<&str>) -> AlertWords {
    match (error, host) {
        (ClientError::Disconnected, Some(host)) => {
            let file = SharedProjectSettings::FILE_NAME;
            connection_dropped(host, t!("error-export-cut-off", file = file))
        }
        _ => something_went_wrong(error.to_string()),
    }
}

/// `None` for a project removed since the click.
fn text_to_export(
    project: &ProjectId,
    reading: SharedSettingsReading,
    cx: &mut App,
) -> Result<Option<String>, AlertWords> {
    let not_exported = |error: String| {
        settings_not_exported(t!(
            "error-unreadable-shared-settings-message",
            file = project
                .join(SharedProjectSettings::FILE_NAME)
                .display()
                .to_string(),
            error = error
        ))
    };
    // As written, not as confined, so a teammate's list goes back whole.
    let as_written = match &reading {
        SharedSettingsReading::NoFile => None,
        SharedSettingsReading::Unreadable { reason } => return Err(not_exported(reason.clone())),
        SharedSettingsReading::File { text, .. } => Some(
            SharedProjectSettings::from_file_bytes(text.as_bytes())
                .map_err(|error| not_exported(error.to_string()))?,
        ),
    };
    let Some(settings) = listed_project(project, cx).map(|it| it.settings.clone()) else {
        return Ok(None);
    };
    let export = settings
        .exported_over(as_written.as_ref())
        .map_err(|error| something_went_wrong(error.to_string()))?;
    // Before the bytes can be read, or the user is asked about their own words.
    if let Some(is_trusted) = export.trust_answer {
        record_trust_decision(project, &export.digest, is_trusted, cx);
    }
    Ok(Some(export.text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosts::Hosts;
    use crate::test_support::scratch_project::{
        DROPPED, Scratch, cut_link, host_not_connected, scratch_on_a_host, stall_link,
    };

    fn start_exporting(scratch: &mut Scratch) -> gpui::Task<Result<(), AlertWords>> {
        let project = ProjectId::new(&scratch.repository);
        scratch
            .cx
            .update(|cx| cx.spawn(async move |cx| export(project, cx).await))
    }

    #[test]
    fn an_export_to_a_host_that_is_away_says_it_cannot_be_reached_as_any_click_does() {
        let (mut scratch, daemon) = scratch_on_a_host();
        scratch.cx.update(|cx| cut_link(&daemon, cx));
        let project = ProjectId::new(&scratch.repository);
        scratch.until(|cx| cx.read(|cx| Hosts::of_project(&project, cx).is_none()));

        let exporting = start_exporting(&mut scratch);

        assert_eq!(scratch.finish(exporting), Err(host_not_connected()));
    }

    #[test]
    fn an_export_cut_off_before_its_write_says_the_host_cannot_be_reached() {
        let (mut scratch, daemon) = scratch_on_a_host();
        scratch.cx.update(|cx| stall_link(&daemon, cx));
        let exporting = start_exporting(&mut scratch);
        scratch.cx.run_until_parked();

        scratch.cx.update(|cx| cut_link(&daemon, cx));

        assert_eq!(scratch.finish(exporting), Err(host_not_connected()));
    }

    #[test]
    fn an_export_cut_off_in_its_write_says_the_host_may_still_finish_it() {
        let words = write_failure(&ClientError::Disconnected, Some("box"));

        assert_eq!(words.title, DROPPED);
        assert_eq!(
            words.message,
            "The host may still finish writing .multishell.json."
        );
    }
}
