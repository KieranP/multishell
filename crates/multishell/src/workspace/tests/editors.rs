use super::*;
use crate::editor_detection::EditorDetection;
use crate::editor_detection::set_known_editors_for_test;
use crate::editor_launch::editor_runs_for_test;
use crate::editor_launch::fail_editor_runs_for_test;
use crate::editor_launch::open_file_in_editor;
use crate::editor_launch::open_worktree_in_editor;
use multishell_core::integrations::editors::FilePlace;
use multishell_daemon::EditorRun;
use multishell_daemon::EditorRunFailure;
use multishell_platform::application_opens_for_test;
use multishell_subprocess::program_exit::ProgramExit;

fn window_with_editor(
    editor: Option<&str>,
    on_path: &[&str],
    applications: &'static [&'static str],
) -> (TempDir, TestAppContext) {
    let (folder, mut store) = store_with_one_project();
    store.set_preferred_editor(editor);
    let (cx, _window) = window_over(store);
    let on_path: Vec<String> = on_path.iter().map(|id| (*id).to_owned()).collect();
    cx.update(|cx| {
        let detection = EditorDetection::new(&on_path, |bundle| applications.contains(&bundle));
        set_known_editors_for_test(detection, cx);
    });
    (folder, cx)
}

fn open_the_feature_in_the_editor(cx: &mut TestAppContext) {
    cx.update(|cx| open_worktree_in_editor(&WorktreeId::new(FEATURE), cx));
    cx.run_until_parked();
}

#[test]
fn an_installed_application_is_handed_the_worktrees_folder_and_no_tab_opens() {
    let (_folder, mut cx) = window_with_editor(Some("zed"), &["zed"], &["dev.zed.Zed"]);

    open_the_feature_in_the_editor(&mut cx);

    cx.update(|cx| {
        assert_eq!(
            application_opens_for_test(cx),
            [("dev.zed.Zed", PathBuf::from(FEATURE))]
        );
        assert_eq!(editor_runs_for_test(cx), []);
        assert!(saved_workspace(cx).unwrap().tabs.is_empty());
    });
    assert_eq!(cx.pending_prompt(), None);
}

#[test]
fn an_editors_command_runs_in_the_worktree_under_the_projects_shell() {
    let (_folder, mut cx) = window_with_editor(Some("vscode"), &["vscode"], &[]);
    cx.update(|cx| {
        change(cx, |store| {
            store.set_preferred_shell(Some("/bin/bash"));
            let mut settings = store.workspace().projects[0].settings.clone();
            settings.preferred_shell_id = Some("/opt/homebrew/bin/fish".to_owned());
            store.set_project_settings(&ProjectId::new(REPOSITORY), settings);
        });
    });

    open_the_feature_in_the_editor(&mut cx);

    cx.update(|cx| {
        assert_eq!(
            editor_runs_for_test(cx),
            [EditorRun {
                editor: "vscode".to_owned(),
                target: PathBuf::from(FEATURE),
                place: None,
                directory: PathBuf::from(FEATURE),
                shell: Some(PathBuf::from("/opt/homebrew/bin/fish")),
            }]
        );
    });
    assert_eq!(cx.pending_prompt(), None);
}

fn open_a_file_of_the_feature(place: Option<FilePlace>, cx: &mut TestAppContext) -> PathBuf {
    let file = Path::new(FEATURE).join("src/a b.rs");
    cx.update(|cx| open_file_in_editor(&WorktreeId::new(FEATURE), &file, place, cx));
    cx.run_until_parked();
    file
}

#[test]
fn a_file_with_no_editor_chosen_opens_as_text_with_no_alert() {
    let (_folder, mut cx) = window_with_editor(None, &["vscode"], &[]);

    let file = open_a_file_of_the_feature(None, &mut cx);

    assert_eq!(
        cx.update(|cx| multishell_platform::text_editor_opens_for_test(cx)),
        [file]
    );
    assert_eq!(cx.pending_prompt(), None);
}

#[test]
fn a_files_line_goes_to_the_editors_command_run_in_the_files_worktree() {
    let (_folder, mut cx) = window_with_editor(Some("zed"), &["zed"], &["dev.zed.Zed"]);
    let place = FilePlace {
        line: 12,
        column: Some(5),
    };

    let file = open_a_file_of_the_feature(Some(place), &mut cx);

    cx.update(|cx| {
        assert_eq!(
            editor_runs_for_test(cx),
            [EditorRun {
                editor: "zed".to_owned(),
                target: file,
                place: Some(place),
                directory: PathBuf::from(FEATURE),
                shell: None,
            }]
        );
        assert_eq!(application_opens_for_test(cx), []);
    });
}

#[test]
fn a_terminal_editor_opens_no_tab_where_the_worktrees_folder_went_missing() {
    let (_folder, mut cx) = window_with_editor(Some("helix"), &["helix"], &[]);
    cx.update(|cx| lose_folder_for_test(FEATURE, cx));

    open_the_feature_in_the_editor(&mut cx);

    assert!(cx.has_pending_prompt());
    assert!(cx.update(|cx| saved_workspace(cx).unwrap().sessions.is_empty()));
}

#[test]
fn no_editor_opens_a_worktree_whose_folder_went_missing() {
    let editors: [(&str, &[&str], &'static [&'static str]); 3] = [
        ("zed", &[], &["dev.zed.Zed"]),
        ("vscode", &["vscode"], &[]),
        ("sublime", &[], &[]),
    ];
    for (editor, on_path, applications) in editors {
        let (_folder, mut cx) = window_with_editor(Some(editor), on_path, applications);
        cx.update(|cx| lose_folder_for_test(FEATURE, cx));

        open_the_feature_in_the_editor(&mut cx);

        let (title, _message) = cx.pending_prompt().unwrap_or_else(|| panic!("{editor}"));
        assert_eq!(title, "Worktree directory is missing", "{editor}");
        cx.update(|cx| {
            assert_eq!(editor_runs_for_test(cx), [], "{editor}");
            assert_eq!(application_opens_for_test(cx), [], "{editor}");
        });
    }
}

#[test]
fn a_file_goes_to_an_application_but_to_no_editors_command_where_the_folder_went_missing() {
    let (_folder, mut cx) = window_with_editor(Some("zed"), &[], &["dev.zed.Zed"]);
    cx.update(|cx| lose_folder_for_test(FEATURE, cx));
    open_a_file_of_the_feature(None, &mut cx);
    assert!(!cx.has_pending_prompt());
    assert_eq!(cx.update(|cx| application_opens_for_test(cx).len()), 1);

    let (_folder, mut cx) = window_with_editor(Some("vscode"), &["vscode"], &[]);
    cx.update(|cx| lose_folder_for_test(FEATURE, cx));
    open_a_file_of_the_feature(None, &mut cx);
    assert!(cx.has_pending_prompt());
    assert_eq!(cx.update(|cx| editor_runs_for_test(cx)), []);
}

/// The title and command of the feature worktree's one tab.
fn title_and_command_in_the_feature(cx: &App) -> (String, Option<Vec<String>>) {
    let workspace = saved_workspace(cx).unwrap();
    let feature = WorktreeId::new(FEATURE);
    let tabs: Vec<_> = workspace.tabs_in(&feature).collect();
    assert_eq!(tabs.len(), 1);
    let session = workspace.session(tabs[0].focused_session_id).unwrap();
    (session.title.clone(), session.command.clone())
}

#[test]
fn a_terminal_editors_file_is_a_tab_of_its_worktree_brought_into_view() {
    let (_folder, mut cx) = window_with_editor(Some("helix"), &["helix"], &[]);

    let file = open_a_file_of_the_feature(None, &mut cx);

    cx.update(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        let (title, command) = title_and_command_in_the_feature(cx);
        assert_eq!(title, "Helix");
        assert_eq!(
            command,
            Some(vec!["hx".to_owned(), file.display().to_string()])
        );
        assert_eq!(
            workspace.selected_worktree_id.as_deref(),
            Some(Path::new(FEATURE))
        );
    });
}

#[test]
fn a_terminal_editor_opens_as_a_tab_of_its_worktree_brought_into_view_past_the_board() {
    let (_folder, mut cx) = window_with_editor(Some("nvim"), &["nvim"], &[]);
    cx.update(|cx| {
        change(cx, |store| {
            store.select_worktree(Some(&WorktreeId::new(REPOSITORY)))
        });
        agents::set_board_shown(true, cx);
    });

    open_the_feature_in_the_editor(&mut cx);

    cx.update(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        let (title, command) = title_and_command_in_the_feature(cx);
        assert_eq!(title, "Neovim");
        assert_eq!(command, Some(vec!["nvim".to_owned(), ".".to_owned()]));
        assert_eq!(
            workspace.selected_worktree_id.as_deref(),
            Some(Path::new(FEATURE))
        );
        assert!(!agents::is_board_shown(cx));
        assert_eq!(editor_runs_for_test(cx), []);
    });
    assert_eq!(cx.pending_prompt(), None);
}

#[test]
fn the_custom_commands_tab_reads_the_path_from_a_variable_its_pane_is_given() {
    let (_folder, mut cx) = window_with_editor(Some("custom"), &[], &[]);
    cx.update(|cx| change(cx, |store| store.set_custom_editor_command("my-editor")));

    open_the_feature_in_the_editor(&mut cx);

    cx.update(|cx| {
        let workspace = saved_workspace(cx).unwrap();
        let (title, command) = title_and_command_in_the_feature(cx);
        assert_eq!(title, "my-editor");
        assert_eq!(
            command,
            Some(vec![
                "eval".to_owned(),
                r#"my-editor "$MULTISHELL_WORKTREE_PATH""#.to_owned()
            ])
        );
        let worktree = workspace.worktree(&WorktreeId::new(FEATURE)).unwrap();
        let home = crate::worktrees::shell_home(workspace, worktree);
        assert!(
            home.environment
                .contains(&("MULTISHELL_WORKTREE_PATH".to_owned(), FEATURE.to_owned()))
        );
    });
}

#[test]
fn a_custom_editor_with_no_command_written_says_where_to_type_one() {
    let (_folder, mut cx) = window_with_editor(Some("custom"), &[], &[]);

    open_the_feature_in_the_editor(&mut cx);

    assert_eq!(
        cx.pending_prompt(),
        Some((
            "No editor command".to_owned(),
            "Type the command in Settings > General, with {path} for the worktree.".to_owned()
        ))
    );
    cx.update(|cx| assert!(saved_workspace(cx).unwrap().tabs.is_empty()));
}

#[test]
fn a_worktree_opened_with_no_editor_chosen_or_installed_says_so() {
    let (_folder, mut cx) = window_with_editor(None, &["vscode"], &[]);
    open_the_feature_in_the_editor(&mut cx);
    let none_chosen = cx.pending_prompt().unwrap();

    let (_folder, mut cx) = window_with_editor(Some("vscode"), &[], &[]);
    open_the_feature_in_the_editor(&mut cx);
    let not_installed = cx.pending_prompt().unwrap();

    assert_eq!(
        none_chosen,
        (
            "No editor chosen".to_owned(),
            "Pick a preferred editor in Settings > General.".to_owned()
        )
    );
    assert_eq!(not_installed.0, "Visual Studio Code is not installed");
    assert!(
        not_installed
            .1
            .starts_with("Install Visual Studio Code, or")
    );
}

#[test]
fn an_editors_command_that_fails_is_named_in_an_alert_with_how_it_ended() {
    let (_folder, mut cx) = window_with_editor(Some("vscode"), &["vscode"], &[]);
    cx.update(|cx| {
        fail_editor_runs_for_test(EditorRunFailure::Ended(ProgramExit::Code(127)), cx);
    });

    open_the_feature_in_the_editor(&mut cx);

    assert_eq!(
        cx.pending_prompt(),
        Some((
            "Visual Studio Code failed".to_owned(),
            "Exit status 127.".to_owned()
        ))
    );
}

#[test]
fn a_worktree_being_removed_is_not_opened_in_the_editor() {
    let (_folder, mut cx) = window_with_editor(Some("zed"), &[], &["dev.zed.Zed"]);
    cx.update(|cx| {
        crate::worktrees::begin_stage_for_test(
            &WorktreeId::new(FEATURE),
            &ProjectId::new(REPOSITORY),
            crate::worktrees::Stage::PreDeleteHook,
            cx,
        );
    });

    open_the_feature_in_the_editor(&mut cx);

    cx.update(|cx| assert_eq!(application_opens_for_test(cx), []));
}
