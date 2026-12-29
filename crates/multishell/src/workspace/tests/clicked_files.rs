use super::*;
use crate::editor_detection::EditorDetection;
use crate::editor_detection::set_known_editors_for_test;
use crate::editor_launch::editor_runs_for_test;
use multishell_core::integrations::editors::FilePlace;
use multishell_daemon::EditorRun;

fn clicked_file_on_the_box(path: &str, line: Option<usize>) -> ClickedFile {
    ClickedFile {
        pane: PaneId::new(),
        host: Some("box".to_owned()),
        path: PathBuf::from("/printed/name"),
        resolved_path: PathBuf::from(path),
        line,
        column: None,
    }
}

#[test]
fn a_clicked_file_on_another_host_opens_in_a_tab_at_its_line_in_the_worktree_holding_it() {
    let (_folder, mut store) = store_with_a_project_on(Some("box"));
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (mut cx, window) = window_over(store);
    cx.run_until_parked();

    let file = clicked_file_on_the_box("/repos/feature/src/a.rs", Some(12));
    assert!(cx.update(|cx| open_clicked_file(file, cx)));

    let feature = WorktreeId::new(FEATURE);
    let (selected, tab) = cx.update(|cx| {
        let saved = saved_workspace(cx).unwrap();
        (
            saved.selected_worktree_id.clone(),
            saved.file_tabs[0].clone(),
        )
    });
    assert_eq!(selected.as_ref(), Some(&WorktreeId::new(&feature)));
    assert_eq!(
        (tab.worktree_id, tab.path.as_str()),
        (feature.clone(), "src/a.rs")
    );
    let line = window
        .update(&mut cx, |workspace, _, cx| {
            let area = workspace.tab_area_of(&feature, cx).unwrap();
            let view = area.read(cx).file_tab(tab.id).unwrap();
            view.read(cx).line_to_show_for_test()
        })
        .unwrap();
    assert_eq!(line, Some(12));
}

#[test]
fn a_clicked_file_on_another_host_in_no_worktree_opens_no_tab() {
    let (_folder, store) = store_with_a_project_on(Some("box"));
    let (cx, _window) = window_over(store);

    let file = clicked_file_on_the_box("/etc/hosts", None);
    assert!(!cx.update(|cx| open_clicked_file(file, cx)));

    assert!(cx.update(|cx| saved_workspace(cx).unwrap().file_tabs.is_empty()));
}

#[test]
fn a_clicked_file_opens_in_the_editor_at_its_place_from_the_panes_worktree_wherever_it_is() {
    let (_folder, mut store) = store_with_one_project();
    store.set_preferred_editor(Some("zed"));
    let tab = store
        .open_tab(&WorktreeId::new(FEATURE), None, None)
        .unwrap();
    let (cx, _window) = window_over(store);
    let file = ClickedFile {
        pane: tab.focused_session_id,
        host: None,
        path: PathBuf::from("/printed/name.rs"),
        resolved_path: PathBuf::from("/private/printed/name.rs"),
        line: Some(12),
        column: Some(5),
    };
    let opened = cx.update(|cx| {
        set_known_editors_for_test(EditorDetection::new(&["zed".to_owned()], |_| false), cx);
        open_clicked_file(file.clone(), cx)
    });
    cx.run_until_parked();

    assert!(opened);
    let run = EditorRun {
        editor: "zed".to_owned(),
        target: file.path,
        place: Some(FilePlace {
            line: 12,
            column: Some(5),
        }),
        directory: PathBuf::from(FEATURE),
        shell: None,
    };
    cx.update(|cx| {
        assert_eq!(editor_runs_for_test(cx), [run]);
        assert!(saved_workspace(cx).unwrap().file_tabs.is_empty());
    });
}
