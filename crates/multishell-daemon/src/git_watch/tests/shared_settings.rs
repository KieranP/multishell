use super::*;

fn is_file_of(reading: &SharedSettingsReading, written: &str) -> bool {
    matches!(reading, SharedSettingsReading::File { text, .. } if text == written)
}

/// The next reading of the project's `.multishell.json` that `holds` accepts.
async fn shared_settings_where(
    watch: &mut Watching,
    holds: impl Fn(&SharedSettingsReading) -> bool,
) -> SharedSettingsReading {
    watch
        .until(|event| match event {
            GitStateEvent::SharedSettings { reading, .. } if holds(&reading) => Some(reading),
            _ => None,
        })
        .await
}

#[tokio::test]
async fn a_projects_shared_settings_are_read_at_first_watch_and_as_they_change_behind_other_apps() {
    let (_scratch, top) = repository();
    let file = top.join(".multishell.json");
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], false)).await;
    let first = shared_settings_where(&mut watch, |_| true).await;
    assert_eq!(first, SharedSettingsReading::NoFile);

    for written in [
        r#"{ "postCreateHook": "npm ci" }"#,
        r#"{ "postCreateHook": "make" }"#,
    ] {
        std::fs::write(&file, written).unwrap();
        shared_settings_where(&mut watch, |it| is_file_of(it, written)).await;
    }
    std::fs::remove_file(&file).unwrap();

    shared_settings_where(&mut watch, |it| *it == SharedSettingsReading::NoFile).await;
}

#[tokio::test]
async fn a_project_that_goes_missing_keeps_its_shared_settings_as_last_read() {
    let (scratch, top) = repository();
    std::fs::write(top.join(".multishell.json"), "{}").unwrap();
    let mut watch = watching(order_of(&top, vec![worktree(&top, "main", true)], false)).await;
    shared_settings_where(&mut watch, |_| true).await;

    std::fs::rename(&top, scratch.path().join("away")).unwrap();
    watch
        .until(|event| {
            matches!(
                event,
                GitStateEvent::ProjectPresence {
                    is_missing: true,
                    ..
                }
            )
            .then_some(())
        })
        .await;

    let reads_again = watch
        .sees_within(Duration::from_secs(6), |event| {
            matches!(event, GitStateEvent::SharedSettings { .. })
        })
        .await;
    assert!(!reads_again);
}
