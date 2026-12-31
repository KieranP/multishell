//! The built `multishell` asking a stand-in app: what each command line asks,
//! and what it says of a refusal or of no answer.

use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::files_panel::ServicePage;
use multishell_core::shared::layout::{ProjectPlacement, SplitAxis, TabPlacement};
use multishell_daemon::control::{
    ControlRefusal, ControlReply, ControlRequest, ControlSettingsPage, ControlView, FindBarAction,
    NewTabOrder, NewWorktreeOrder, PaneProgramOrder, ProjectReference, QuickSwitcherOrder,
    ReportedState, ResizablePanel, ScrollOrder, ScrollTarget, SessionStateReport, SplitPaneOrder,
    WorktreeRemovalOrder, WorktreeUpdateOrder, wire_uuid,
};
use multishell_git::{TextSearchQuery, UpdateMethod};
use multishell_test_support::scratch::scratch_dir;
use uuid::Uuid;

use super::support::{Listener, Run, run, run_with_input};
use super::{CONTROL_SOCKET, WORKTREE, asked_from, described_in};

fn asked(line: &[&str], reply: ControlReply) -> (Run, Vec<ControlRequest>) {
    asked_from(None, line, vec![reply])
}

#[test]
fn each_command_asks_for_what_its_words_say() {
    let id = Uuid::new_v4();
    let id_text = id.to_string();
    let update = |method, force, allows_rewriting_pushed_branch| ControlRequest::UpdateWorktree {
        order: WorktreeUpdateOrder {
            worktree: "w-89abcdef".into(),
            method,
            force,
            allows_rewriting_pushed_branch,
        },
    };
    let run_action = |name: &str, restart, force| ControlRequest::RunAction {
        worktree: "w-89abcdef".into(),
        name: name.to_owned(),
        restart,
        force,
    };
    let scroll = |target, points_per_second, seconds| ControlRequest::ScrollView {
        order: ScrollOrder {
            target,
            points_per_second,
            seconds,
        },
    };
    let other = Uuid::new_v4();
    let other_text = other.to_string();
    let folder_run_in = std::env::current_dir().unwrap().display().to_string();
    let remove = |forces_branch_deletion, force| ControlRequest::RemoveWorktree {
        order: WorktreeRemovalOrder {
            worktree: "w-89abcdef".into(),
            deletes_branch: true,
            forces_branch_deletion,
            force,
        },
    };
    let split = |axis, tab_id, agent: Option<(&str, &str)>, command| ControlRequest::SplitPane {
        order: SplitPaneOrder {
            axis,
            tab_id,
            pane_id: None,
            program: PaneProgramOrder {
                agent_id: agent.map(|it| it.0.to_owned()),
                task: agent.map(|it| it.1.to_owned()),
                command,
            },
        },
    };
    let choose_menu_item = |path: [&str; 2]| ControlRequest::PerformMenuItem {
        path: path.map(str::to_owned).to_vec(),
    };
    let lines: [(&[&str], ControlRequest); 113] = [
        (
            &["actions", "list", "w-89abcdef"],
            ControlRequest::ListActions {
                worktree: "w-89abcdef".into(),
            },
        ),
        (
            &["actions", "run", "w-89abcdef", "Run Migrations"],
            run_action("Run Migrations", false, false),
        ),
        (
            &["actions", "run", "w-89abcdef", "Serve", "--restart"],
            run_action("Serve", true, false),
        ),
        (
            &[
                "actions",
                "run",
                "w-89abcdef",
                "Serve",
                "--restart",
                "--force",
            ],
            run_action("Serve", true, true),
        ),
        (&["info"], ControlRequest::Info {}),
        (
            &["debug", "tools", "on"],
            ControlRequest::SetDebugTools { enabled: true },
        ),
        (
            &["debug", "tools", "off"],
            ControlRequest::SetDebugTools { enabled: false },
        ),
        (
            &["debug", "info", "show"],
            ControlRequest::SetDebugInfo { shown: true },
        ),
        (
            &["debug", "info", "hide"],
            ControlRequest::SetDebugInfo { shown: false },
        ),
        (
            &["debug", "samples"],
            ControlRequest::DebugSamples { last: 1 },
        ),
        (
            &["debug", "samples", "--last", "30"],
            ControlRequest::DebugSamples { last: 30 },
        ),
        (
            &["debug", "samples", "--summary"],
            ControlRequest::DebugSummary { last: 60 },
        ),
        (&["debug", "memory"], ControlRequest::DebugMemory {}),
        (&["debug", "git"], ControlRequest::DebugGitRuns { last: 20 }),
        (
            &["debug", "mark", "opened the list"],
            ControlRequest::MarkDebugSample {
                name: "opened the list".to_owned(),
            },
        ),
        (
            &["debug", "scroll", "sidebar", "--seconds", "2"],
            scroll(
                ScrollTarget::Panel {
                    panel: ResizablePanel::Sidebar,
                },
                3_000.0,
                2.0,
            ),
        ),
        (
            &[
                "debug", "scroll", "pane", &id_text, "--up", "--speed", "900",
            ],
            scroll(ScrollTarget::Pane { id }, -900.0, 3.0),
        ),
        (&["projects", "list"], ControlRequest::ListProjects {}),
        (
            &["projects", "add", "/repo"],
            ControlRequest::AddProject {
                path: "/repo".to_owned(),
                host: None,
            },
        ),
        (
            &["projects", "add", "/srv/repo", "--host", "me@build-box"],
            ControlRequest::AddProject {
                path: "/srv/repo".to_owned(),
                host: Some("me@build-box".to_owned()),
            },
        ),
        (
            &["config", "global", "set", "themeID", "multishell.light"],
            ControlRequest::WriteGlobalSetting {
                key: "themeID".to_owned(),
                value: "multishell.light".to_owned(),
            },
        ),
        (
            &["config", "global", "list"],
            ControlRequest::ReadGlobalSettings { key: None },
        ),
        (
            &["config", "global", "get", "fontSize"],
            ControlRequest::ReadGlobalSettings {
                key: Some("fontSize".to_owned()),
            },
        ),
        (
            &["projects", "remove", "p-89abcdef"],
            ControlRequest::RemoveProject {
                project: "p-89abcdef".into(),
                force: false,
            },
        ),
        (
            &["projects", "remove", "p-89abcdef", "--force"],
            ControlRequest::RemoveProject {
                project: "p-89abcdef".into(),
                force: true,
            },
        ),
        (
            &["projects", "move", "p-89abcdef", "--before", "p-01234567"],
            ControlRequest::MoveProject {
                project: "p-89abcdef".into(),
                placement: ProjectPlacement::Above,
                anchor: "p-01234567".into(),
            },
        ),
        (
            &["projects", "move", "p-89abcdef", "--after", "p-01234567"],
            ControlRequest::MoveProject {
                project: "p-89abcdef".into(),
                placement: ProjectPlacement::Below,
                anchor: "p-01234567".into(),
            },
        ),
        (
            &["projects", "expand", "p-89abcdef"],
            ControlRequest::SetProjectExpanded {
                project: "p-89abcdef".into(),
                expanded: true,
            },
        ),
        (
            &["projects", "collapse", "p-89abcdef"],
            ControlRequest::SetProjectExpanded {
                project: "p-89abcdef".into(),
                expanded: false,
            },
        ),
        (
            &["projects", "expand-hidden", "p-89abcdef"],
            ControlRequest::SetHiddenSectionExpanded {
                project: "p-89abcdef".into(),
                expanded: true,
            },
        ),
        (
            &["projects", "collapse-hidden", "p-89abcdef"],
            ControlRequest::SetHiddenSectionExpanded {
                project: "p-89abcdef".into(),
                expanded: false,
            },
        ),
        (
            &["projects", "refresh", "p-89abcdef"],
            ControlRequest::RefreshProject {
                project: "p-89abcdef".into(),
            },
        ),
        (&["sidebar", "list"], ControlRequest::ListSidebar {}),
        (&["ui", "menu"], ControlRequest::ListMenuItems {}),
        (
            &["ui", "filter", "feat"],
            ControlRequest::FilterSidebar {
                text: "feat".to_owned(),
            },
        ),
        (
            &["ui", "filter"],
            ControlRequest::FilterSidebar {
                text: String::new(),
            },
        ),
        (
            &["window", "size", "1280", "800"],
            ControlRequest::ResizeWindow {
                width: 1280.0,
                height: 800.0,
            },
        ),
        (
            &["window", "full-screen", "on"],
            ControlRequest::SetFullScreen { on: true },
        ),
        (
            &["window", "sidebar-width", "320"],
            ControlRequest::SetPanelWidth {
                panel: ResizablePanel::Sidebar,
                width: 320.0,
            },
        ),
        (
            &["window", "panel-width", "400"],
            ControlRequest::SetPanelWidth {
                panel: ResizablePanel::FilesPanel,
                width: 400.0,
            },
        ),
        (
            &[
                "tabs",
                "open",
                "w-89abcdef",
                "--agent",
                "claude",
                "--prompt",
                "Fix it",
            ],
            ControlRequest::NewTab {
                order: NewTabOrder {
                    worktree: "w-89abcdef".into(),
                    program: PaneProgramOrder {
                        agent_id: Some("claude".to_owned()),
                        task: Some("Fix it".to_owned()),
                        command: None,
                    },
                },
            },
        ),
        (
            &["tabs", "select", &id_text],
            ControlRequest::SelectTab { id },
        ),
        (
            &["tabs", "list"],
            ControlRequest::ListTabs { worktree: None },
        ),
        (
            &["tabs", "list", "w-89abcdef"],
            ControlRequest::ListTabs {
                worktree: Some("w-89abcdef".into()),
            },
        ),
        (
            &["tabs", "show", &id_text],
            ControlRequest::DescribeTab { id },
        ),
        (
            &["tabs", "rename", &id_text, "Server"],
            ControlRequest::RenameTab {
                id,
                title: Some("Server".to_owned()),
            },
        ),
        (
            &["tabs", "rename", &id_text, "--", "- wip"],
            ControlRequest::RenameTab {
                id,
                title: Some("- wip".to_owned()),
            },
        ),
        (
            &["tabs", "rename", &id_text],
            ControlRequest::RenameTab { id, title: None },
        ),
        (
            &["tabs", "clear-status", &id_text],
            ControlRequest::ClearTabState { id },
        ),
        (
            &["panes", "show", &id_text],
            ControlRequest::DescribePane { id },
        ),
        (
            &["panes", "clear-status", &id_text],
            ControlRequest::ClearPaneState { id },
        ),
        (
            &["worktrees", "clear-status", "w-89abcdef"],
            ControlRequest::ClearWorktreeState {
                worktree: "w-89abcdef".into(),
            },
        ),
        (
            &["worktrees", "update", "w-89abcdef", "--merge"],
            update(UpdateMethod::Merge, false, false),
        ),
        (
            &["worktrees", "update", "w-89abcdef", "--merge", "--force"],
            update(UpdateMethod::Merge, true, false),
        ),
        (
            &[
                "worktrees",
                "update",
                "w-89abcdef",
                "--rebase",
                "--rewrite-pushed",
            ],
            update(UpdateMethod::Rebase, false, true),
        ),
        (
            &["tabs", "open-all-changes", "w-89abcdef"],
            ControlRequest::OpenAllChangesTab {
                worktree: "w-89abcdef".into(),
            },
        ),
        (
            &["tabs", "open-file", "w-89abcdef", "src/main.rs"],
            ControlRequest::OpenFileTab {
                worktree: "w-89abcdef".into(),
                path: "src/main.rs".to_owned(),
            },
        ),
        (
            &["tabs", "step", &id_text, "--next"],
            ControlRequest::StepToChange {
                tab: id,
                direction: CycleDirection::Next,
            },
        ),
        (
            &["tabs", "step", &id_text, "--previous"],
            ControlRequest::StepToChange {
                tab: id,
                direction: CycleDirection::Previous,
            },
        ),
        (
            &["tabs", "find", &id_text, "TODO"],
            ControlRequest::FindInFileTab {
                id,
                action: FindBarAction::Open {
                    text: "TODO".to_owned(),
                },
            },
        ),
        (
            &["tabs", "find", &id_text, "--next"],
            ControlRequest::FindInFileTab {
                id,
                action: FindBarAction::Next {},
            },
        ),
        (
            &["tabs", "find", &id_text, "--previous"],
            ControlRequest::FindInFileTab {
                id,
                action: FindBarAction::Previous {},
            },
        ),
        (
            &["tabs", "find", &id_text, "--close"],
            ControlRequest::FindInFileTab {
                id,
                action: FindBarAction::Close {},
            },
        ),
        (
            &["ui", "show", "pull-request"],
            ControlRequest::ShowServicePage {
                page: ServicePage::PullRequest,
                worktree: None,
            },
        ),
        (
            &["ui", "show", "ci", "w-89abcdef"],
            ControlRequest::ShowServicePage {
                page: ServicePage::CiRuns,
                worktree: Some("w-89abcdef".into()),
            },
        ),
        (
            &["debug", "services", "clear"],
            ControlRequest::StandInServices { json: None },
        ),
        (
            &["config", "project", "p-89abcdef", "get", "branchPrefix"],
            ControlRequest::ReadProjectSettings {
                project: "p-89abcdef".into(),
                key: Some("branchPrefix".to_owned()),
            },
        ),
        (
            &["config", "project", "p-89abcdef", "set", "iconTint", "3"],
            ControlRequest::WriteProjectSetting {
                project: "p-89abcdef".into(),
                key: "iconTint".to_owned(),
                value: "3".to_owned(),
            },
        ),
        (
            &["projects", "fetch", "p-89abcdef"],
            ControlRequest::FetchProject {
                project: "p-89abcdef".into(),
            },
        ),
        (
            &["worktrees", "list"],
            ControlRequest::ListWorktrees { project: None },
        ),
        (
            &["worktrees", "list", "p-89abcdef"],
            ControlRequest::ListWorktrees {
                project: Some("p-89abcdef".into()),
            },
        ),
        (
            &[
                "worktrees",
                "add",
                "p-89abcdef",
                "feat/x",
                "--from",
                "main",
                "--agent",
                "codex",
                "--prompt",
                "Fix it",
                "--background",
            ],
            ControlRequest::NewWorktree {
                order: NewWorktreeOrder {
                    branch: "feat/x".to_owned(),
                    project: ProjectReference::Id {
                        id: "p-89abcdef".into(),
                    },
                    creates_branch: true,
                    start_point: Some("main".to_owned()),
                    agent_id: Some("codex".to_owned()),
                    task: Some("Fix it".to_owned()),
                    selects_worktree: false,
                },
            },
        ),
        (
            &["worktrees", "add", "feat/x"],
            ControlRequest::NewWorktree {
                order: NewWorktreeOrder {
                    branch: "feat/x".to_owned(),
                    project: ProjectReference::Holding {
                        directory: folder_run_in,
                    },
                    creates_branch: true,
                    start_point: None,
                    agent_id: None,
                    task: None,
                    selects_worktree: true,
                },
            },
        ),
        (
            &["worktrees", "remove", "w-89abcdef", "--delete-branch"],
            remove(false, false),
        ),
        (
            &[
                "worktrees",
                "remove",
                "w-89abcdef",
                "--force-delete-branch",
                "--force",
            ],
            remove(true, true),
        ),
        (
            &["worktrees", "select", "w-89abcdef"],
            ControlRequest::SelectWorktree {
                worktree: "w-89abcdef".into(),
            },
        ),
        (
            &["worktrees", "show", "w-89abcdef"],
            ControlRequest::DescribeWorktree {
                worktree: "w-89abcdef".into(),
            },
        ),
        (
            &["worktrees", "rename", "w-89abcdef", "Trunk"],
            ControlRequest::RenameWorktree {
                worktree: "w-89abcdef".into(),
                name: Some("Trunk".to_owned()),
            },
        ),
        (
            &["worktrees", "rename", "w-89abcdef"],
            ControlRequest::RenameWorktree {
                worktree: "w-89abcdef".into(),
                name: None,
            },
        ),
        (
            &["worktrees", "auto-rename", "w-89abcdef"],
            ControlRequest::AutoRenameWorktree {
                worktree: "w-89abcdef".into(),
            },
        ),
        (
            &["worktrees", "hide", "w-89abcdef"],
            ControlRequest::SetWorktreeHidden {
                worktree: "w-89abcdef".into(),
                hidden: true,
            },
        ),
        (
            &["worktrees", "unhide", "w-89abcdef"],
            ControlRequest::SetWorktreeHidden {
                worktree: "w-89abcdef".into(),
                hidden: false,
            },
        ),
        (
            &["worktrees", "resize-groups", "w-89abcdef", "2", "1"],
            ControlRequest::ResizeGroups {
                worktree: "w-89abcdef".into(),
                shares: vec![2.0, 1.0],
            },
        ),
        (
            &["tabs", "close", &id_text, "--force"],
            ControlRequest::CloseTab { id, force: true },
        ),
        (
            &["tabs", "move", &id_text, "--after", &other_text],
            ControlRequest::MoveTab {
                id,
                placement: TabPlacement::After,
                anchor: other,
            },
        ),
        (
            &["tabs", "move", &id_text, "--worktree", "w-89abcdef"],
            ControlRequest::MoveTabToWorktree {
                id,
                worktree: "w-89abcdef".into(),
            },
        ),
        (
            &["tabs", "move", &id_text, "--new-group"],
            ControlRequest::MoveTabToNewGroup { id },
        ),
        (
            &["tabs", "resize", &id_text, "1", "2", "--at", "1,0"],
            ControlRequest::ResizeSplit {
                tab: id,
                path: vec![1, 0],
                shares: vec![1.0, 2.0],
            },
        ),
        (
            &["tabs", "resize", &id_text, "1", "1"],
            ControlRequest::ResizeSplit {
                tab: id,
                path: vec![],
                shares: vec![1.0, 1.0],
            },
        ),
        (
            &["panes", "split"],
            split(SplitAxis::Horizontal, None, None, None),
        ),
        (
            &["panes", "split", "--down", "--", "npm", "run", "dev"],
            split(
                SplitAxis::Vertical,
                None,
                None,
                Some(["npm", "run", "dev"].map(str::to_owned).to_vec()),
            ),
        ),
        (
            &[
                "panes", "split", "--tab", &id_text, "--agent", "claude", "--prompt", "Fix it",
            ],
            split(
                SplitAxis::Horizontal,
                Some(id),
                Some(("claude", "Fix it")),
                None,
            ),
        ),
        (
            &["panes", "select", &id_text],
            ControlRequest::SelectPane { id },
        ),
        (
            &["panes", "close", &id_text],
            ControlRequest::ClosePane { id, force: false },
        ),
        (
            &["ui", "show", "board"],
            ControlRequest::ShowView {
                view: ControlView::AgentBoard,
                project: None,
            },
        ),
        (
            &["ui", "show", "project-settings", "p-89abcdef"],
            ControlRequest::ShowView {
                view: ControlView::ProjectSettings,
                project: Some("p-89abcdef".into()),
            },
        ),
        (
            &[
                "ui",
                "show",
                "project-settings",
                "p-89abcdef",
                "--page",
                "hooks-delete",
            ],
            ControlRequest::ShowSettingsPage {
                page: ControlSettingsPage::HooksDelete,
                is_in_project: true,
                project: Some("p-89abcdef".into()),
            },
        ),
        (
            &["ui", "hide", "settings"],
            ControlRequest::HideView {
                view: ControlView::Settings,
            },
        ),
        (&["ui", "dismiss"], ControlRequest::DismissPresentation {}),
        (
            &["ui", "menu", "View > Enable Debug Tools"],
            choose_menu_item(["View", "Enable Debug Tools"]),
        ),
        (
            &["ui", "menu", "Edit", "Find…"],
            choose_menu_item(["Edit", "Find…"]),
        ),
        (
            &["ui", "switcher"],
            ControlRequest::QuickSwitcher {
                order: QuickSwitcherOrder::default(),
            },
        ),
        (
            &[
                "ui", "switcher", "split", "--scope", "commands", "--next", "--choose",
            ],
            ControlRequest::QuickSwitcher {
                order: QuickSwitcherOrder {
                    scope: Some("commands".to_owned()),
                    text: Some("split".to_owned()),
                    step: Some(CycleDirection::Next),
                    chooses_selected: true,
                },
            },
        ),
        (&["board", "list"], ControlRequest::ListBoard {}),
        (&["files", "list"], ControlRequest::ListFiles {}),
        (
            &["files", "filter", "swift"],
            ControlRequest::FilterFiles {
                text: "swift".to_owned(),
            },
        ),
        (
            &["files", "filter"],
            ControlRequest::FilterFiles {
                text: String::new(),
            },
        ),
        (
            &["files", "expand", "src"],
            ControlRequest::SetFilesFolderExpanded {
                path: "src".to_owned(),
                expanded: true,
            },
        ),
        (
            &["files", "collapse", "src"],
            ControlRequest::SetFilesFolderExpanded {
                path: "src".to_owned(),
                expanded: false,
            },
        ),
        (
            &[
                "files",
                "search",
                "marker",
                "--case",
                "--word",
                "--regex",
                "--paths",
                "src/ !*.md",
            ],
            ControlRequest::SearchFiles {
                query: TextSearchQuery {
                    text: "marker".to_owned(),
                    matches_case: true,
                    matches_whole_word: true,
                    is_regular_expression: true,
                    paths: "src/ !*.md".to_owned(),
                },
            },
        ),
        (
            &["files", "search", "--case", "--", "-x"],
            ControlRequest::SearchFiles {
                query: TextSearchQuery {
                    text: "-x".to_owned(),
                    matches_case: true,
                    ..TextSearchQuery::default()
                },
            },
        ),
        (
            &["debug", "notifications"],
            ControlRequest::DebugNotifications {},
        ),
        (
            &[
                "debug",
                "report",
                &id_text,
                "attention",
                "--agent",
                "claude",
                "--message",
                "Hi",
            ],
            ControlRequest::ReportPaneState {
                report: Box::new(SessionStateReport {
                    pane: Some(id),
                    agent_id: Some("claude".to_owned()),
                    message: Some("Hi".to_owned()),
                    ..SessionStateReport::new(ReportedState::Attention)
                }),
            },
        ),
    ];
    for (line, request) in lines {
        let (output, requests) = asked(line, ControlReply::done());
        assert!(output.succeeded(), "{line:?}: {}", output.standard_error);
        assert_eq!(requests, [request], "{line:?}");
    }
}

#[test]
fn a_tab_command_sends_its_worktree_and_command_and_prints_the_answer() {
    let (output, requests) = asked(
        &["tabs", "open", "w-0123abcd", "--", "npm", "run", "--watch"],
        ControlReply::output("{\"tab\":\"T\"}".to_owned()),
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    assert_eq!(output.standard_output, "{\"tab\":\"T\"}\n");
    let [ControlRequest::NewTab { order }] = requests.as_slice() else {
        panic!("{requests:?}");
    };
    assert_eq!(order.worktree, "w-0123abcd".into());
    assert_eq!(
        order.program.command.as_deref(),
        Some(&["npm".to_owned(), "run".to_owned(), "--watch".to_owned()][..])
    );
    assert_eq!(order.program.agent_id, None);
}

#[test]
fn a_refusal_is_said_in_words_and_exits_one() {
    let id = Uuid::new_v4();
    let (output, _) = asked(
        &["tabs", "select", &id.to_string()],
        ControlReply::refused(ControlRefusal::NoTab { id }),
    );

    assert_eq!(output.status, 1);
    assert!(
        output
            .standard_error
            .contains("`multishell tabs list` names them"),
        "{}",
        output.standard_error
    );
}

#[test]
fn a_step_is_asked_again_while_its_tab_is_read_and_ends_once_answered() {
    let tab = Uuid::new_v4();
    let not_read = || ControlReply::refused(ControlRefusal::FileTabNotRead { id: tab });

    let (output, requests) = asked_from(
        None,
        &["tabs", "step", &tab.to_string(), "--next"],
        vec![not_read(), not_read(), ControlReply::done()],
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    assert_eq!(output.standard_output, "");
    let step = ControlRequest::StepToChange {
        tab,
        direction: CycleDirection::Next,
    };
    assert_eq!(requests, [step.clone(), step.clone(), step]);
}

#[test]
fn a_step_refused_for_another_reason_is_said_at_once() {
    let tab = Uuid::new_v4();
    let other = Uuid::new_v4();
    for refusal in [
        ControlRefusal::NoChangeThatWay { id: tab },
        ControlRefusal::FileTabNotRead { id: other },
    ] {
        let (output, requests) = asked(
            &["tabs", "step", &tab.to_string(), "--previous"],
            ControlReply::refused(refusal.clone()),
        );

        assert_eq!(output.status, 1, "{refusal:?}");
        assert_eq!(requests.len(), 1, "{refusal:?}");
    }
}

#[test]
fn a_find_is_asked_again_while_its_tab_is_read_but_a_close_is_not() {
    let tab = Uuid::new_v4();
    let not_read = ControlReply::refused(ControlRefusal::FileTabNotRead { id: tab });
    let described = ControlReply::output("{}".to_owned());
    for (option, asks, status) in [("TODO", 2, 0), ("--close", 1, 1)] {
        let line = ["tabs", "find", &tab.to_string(), option];
        let replies = vec![not_read.clone(), described.clone()];
        let (output, requests) = asked_from(None, &line, replies);

        assert_eq!(output.status, status, "{option}: {}", output.standard_error);
        assert_eq!(requests.len(), asks, "{option}");
    }
}

#[test]
fn a_panes_find_prints_its_bar_alone_and_null_once_closed() {
    let pane = Uuid::new_v4();
    let pane_text = wire_uuid::text(pane);
    let bar = r#"{"text":"-v","total":3,"selected":0}"#;
    let finds = [
        (
            &["--", "-v"][..],
            FindBarAction::Open {
                text: "-v".to_owned(),
            },
            format!(r#"{{"id":"{pane_text}","worktree":"{WORKTREE}","find":{bar}}}"#),
            serde_json::json!({ "pane": pane_text, "find": { "text": "-v", "total": 3, "selected": 0 } }),
        ),
        (
            &["--close"],
            FindBarAction::Close {},
            format!(r#"{{"id":"{pane_text}","worktree":"{WORKTREE}"}}"#),
            serde_json::json!({ "pane": pane_text, "find": null }),
        ),
    ];
    for (words, action, described, printed) in finds {
        let line = [&["panes", "find", pane_text.as_str()], words].concat();

        let (output, requests) = asked(&line, ControlReply::output(described));

        assert!(output.succeeded(), "{line:?}: {}", output.standard_error);
        assert_eq!(requests, [ControlRequest::FindInPane { id: pane, action }]);
        let said: serde_json::Value = serde_json::from_str(&output.standard_output).unwrap();
        assert_eq!(said, printed);
    }
}

#[test]
fn a_request_too_long_for_the_app_is_said_so_and_not_sent() {
    let text = "a".repeat(64 * 1024 + 1);
    let (output, requests) = asked(
        &["tabs", "open", "w-0123abcd", "--", &text],
        ControlReply::done(),
    );

    assert_eq!(output.status, 1);
    assert!(
        output.standard_error.contains("too long"),
        "{}",
        output.standard_error
    );
    assert!(requests.is_empty());
}

#[test]
fn a_stand_in_is_sent_as_its_text_from_a_file_or_from_standard_input() {
    let json = "{\n  \"ciRuns\": []\n}\n";
    let folder = scratch_dir("stand-in-file");
    let file = folder.path().join("services.json");
    std::fs::write(&file, json).unwrap();
    for source in [file.to_str().unwrap(), "-"] {
        let app = Listener::new(Some(ControlReply::done()));
        let socket = app.path_text();

        let output = run_with_input(
            &["debug", "services", "stand-in", source],
            &[(CONTROL_SOCKET, &socket)],
            json,
        );

        assert!(output.succeeded(), "{source}: {}", output.standard_error);
        let lines = app.lines_up_to_a_barrier();
        assert_eq!(lines.len(), 1, "{source}");
        assert_eq!(
            ControlRequest::parse(&lines[0]).expect("a request"),
            ControlRequest::StandInServices {
                json: Some(json.to_owned()),
            },
            "{source}"
        );
    }
}

#[test]
fn a_stand_in_that_is_missing_not_text_or_too_long_is_said_so_and_not_sent() {
    let folder = scratch_dir("stand-in-file");
    let file = |name: &str, bytes: &[u8]| {
        let path = folder.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_str().unwrap().to_owned()
    };
    let missing = folder.path().join("missing").to_str().unwrap().to_owned();
    let sources = [
        (missing, 1, "reading "),
        (
            file("bytes", &[0xff, 0xfe]),
            2,
            "the stand-in is not UTF-8 text",
        ),
        (
            file("long", "a".repeat(64 * 1024).as_bytes()),
            1,
            "a stand-in goes whole, so give it fewer pull requests and runs",
        ),
    ];
    for (source, status, said) in sources {
        let line = ["debug", "services", "stand-in", source.as_str()];
        let (output, requests) = asked(&line, ControlReply::done());
        assert_eq!(output.status, status, "{source}: {}", output.standard_error);
        assert!(
            output.standard_error.contains(said),
            "{}",
            output.standard_error
        );
        assert!(requests.is_empty(), "{source}");
    }
}

#[test]
fn a_services_page_is_by_default_that_of_the_calling_panes_worktree() {
    let pane = Uuid::new_v4();

    let (output, requests) = asked_from(
        Some(pane),
        &["ui", "show", "ci"],
        vec![described_in(WORKTREE), ControlReply::done()],
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    assert_eq!(
        requests,
        [
            ControlRequest::DescribePane { id: pane },
            ControlRequest::ShowServicePage {
                page: ServicePage::CiRuns,
                worktree: Some(WORKTREE.into()),
            }
        ]
    );
}

#[test]
fn an_app_that_answers_nothing_is_taken_for_an_older_one() {
    let app = Listener::new(None);
    let socket = app.path_text();

    let output = run(&["info"], &[(CONTROL_SOCKET, &socket)]);

    assert_eq!(output.status, 1);
    assert!(
        output.standard_error.contains("older than this helper"),
        "{}",
        output.standard_error
    );
}

#[test]
fn a_path_or_a_name_where_an_id_goes_is_a_usage_error() {
    for line in [&["tabs", "open", "main"][..], &["tabs", "select", "main"]] {
        let output = run(line, &[]);
        assert_eq!(output.status, 2, "{line:?}");
        assert!(output.standard_error.contains("not a"), "{line:?}");
    }
}

#[test]
fn no_app_listening_exits_one_saying_so() {
    let output = run(&["info"], &[]);

    assert_eq!(output.status, 1);
    assert!(
        output.standard_error.contains("could not reach Multishell"),
        "{}",
        output.standard_error
    );
}

#[test]
fn a_control_command_goes_to_its_own_builds_socket_not_the_panes() {
    let pane_app = Listener::new(Some(ControlReply::done()));
    let socket = pane_app.path_text();

    let output = run(&["info"], &[("MULTISHELL_SOCKET", &socket)]);

    assert_eq!(output.status, 1);
    assert!(pane_app.lines_up_to_a_barrier().is_empty());
}

#[test]
fn malformed_control_lines_are_usage_errors_that_ask_nothing() {
    let tab = Uuid::new_v4().to_string();
    let lines: [&[&str]; 94] = [
        &["actions"],
        &["actions", "list"],
        &["actions", "list", "w-89abcdef", "--all"],
        &["actions", "run", "w-89abcdef"],
        &["actions", "run", "main", "Serve"],
        &["actions", "run", "w-89abcdef", "Serve", "--now"],
        &["review"],
        &["review", "add", "a.rs", "9-3", "Backwards."],
        &["review", "add", "a.rs", "0", "No line nought."],
        &["review", "add", "a.rs", "1"],
        &["review", "send", "--to", "not-an-id"],
        &["review", "list", "--worktree", "main"],
        &["review", "list", "--sent"],
        &["review", "clear", "--removed"],
        &["worktrees", "update", "w-89abcdef"],
        &["worktrees", "update", "w-89abcdef", "--merge", "--rebase"],
        &["worktrees", "update", "w-89abcdef", "--merge", "--now"],
        &["worktrees", "update", "feature", "--merge"],
        &["worktrees", "update", "--merge"],
        &["projects", "remove"],
        &["projects", "remove", "widgets"],
        &["projects", "expand", "p-89abcdef", "--force"],
        &["projects", "move", "p-89abcdef"],
        &["projects", "move", "p-89abcdef", "--before", "widgets"],
        &["sidebar"],
        &["sidebar", "list", "extra"],
        &["ui", "filter", "a", "b"],
        &["projects", "add", "a", "b"],
        &["projects", "add", "relative/path", "--host", "build-box"],
        &["projects", "add", "--host", "build-box"],
        &["projects", "add", "/srv/repo", "--host", "-oProxyCommand=x"],
        &["projects", "list", "--all"],
        &["tabs", "open", "--"],
        &["tabs", "open", "w-89abcdef", "--"],
        &["tabs", "open", "--agent", "claude", "--", "make"],
        &["tabs", "frobnicate"],
        &["tabs", "select"],
        &["tabs", "select", &tab, "--force"],
        &["tabs", "open-file", "w-89abcdef"],
        &["tabs", "open-file", "main", "src/main.rs"],
        &["tabs", "open-all-changes", "w-89abcdef", "--force"],
        &["tabs", "open-all-changes"],
        &["tabs", "step", &tab],
        &["tabs", "step", &tab, "--next", "--previous"],
        &["tabs", "step", "--next"],
        &["tabs", "step", "main", "--next"],
        &["tabs", "find", &tab],
        &["tabs", "find", &tab, ""],
        &["tabs", "find", &tab, "TODO", "--next"],
        &["tabs", "find", &tab, "--close", "--previous"],
        &["tabs", "find", &tab, "a", "b"],
        &["tabs", "find", "main", "TODO"],
        &["panes", "find", &tab],
        &["panes", "find", &tab, ""],
        &["panes", "find", &tab, "TODO", "--close"],
        &["panes", "show"],
        &["panes", "type", &tab],
        &["panes", "type", &tab, "ls", "--press"],
        &["panes", "paste", &tab, "ls", "--enter"],
        &["panes", "key", &tab],
        &["panes", "key", &tab, "hyper-c"],
        &["panes", "read", &tab, "--lines", "0"],
        &["panes", "wait", &tab],
        &["panes", "wait", &tab, "--state", "finished"],
        &["panes", "wait", &tab, "--text", "x", "--timeout", "86401"],
        &["config", "global", "set", "themeID"],
        &["config", "elsewhere", "list"],
        &["window", "size", "1280"],
        &["window", "full-screen", "maybe"],
        &["info", "extra"],
        &["quit", "--now"],
        &["debug", "screenshot", "a.png", "b.png"],
        &["debug", "screenshot", "--pane", "not-an-id"],
        &["debug", "screenshot", "--settings", "--pane", &tab],
        &["debug", "tools", "maybe"],
        &["debug", "samples", "--last", "0"],
        &["debug", "samples", "--count", "2"],
        &["debug", "samples", "--summary", "--follow"],
        &["debug", "info", "maybe"],
        &["debug", "info"],
        &["debug", "memory", "now"],
        &["debug", "git", "--last", "none"],
        &["debug", "mark"],
        &["debug", "log", "--since", "soon"],
        &["debug", "log", "--follow", "--since", "5m"],
        &["debug", "services"],
        &["debug", "services", "stand-in"],
        &["debug", "services", "stand-in", "--file"],
        &["debug", "services", "clear", "now"],
        &["ui", "show"],
        &["ui", "show", "ci", "main"],
        &["ui", "show", "ci", "w-89abcdef", "w-01234567"],
        &["ui", "show", "pull-request", "--page", "general"],
        &["ui", "hide", "ci"],
    ];
    for line in lines {
        let (output, requests) = asked(line, ControlReply::done());
        assert_eq!(output.status, 2, "{line:?}: {}", output.standard_error);
        assert!(requests.is_empty(), "{line:?}");
    }
}

#[test]
fn a_split_or_a_resize_that_cannot_be_read_says_what_it_takes() {
    let tab = Uuid::new_v4().to_string();
    let lines: [(&[&str], &str); 3] = [
        (
            &["panes", "split", "--agent", "claude", "--", "make"],
            "not both",
        ),
        (
            &["tabs", "resize", &tab, "--at", "0", "1", "1"],
            "tabs resize takes",
        ),
        (
            &["worktrees", "resize-groups", "w-89abcdef"],
            "worktrees resize-groups takes",
        ),
    ];
    for (line, said) in lines {
        let output = run(line, &[]);
        assert_eq!(output.status, 2, "{line:?}");
        assert!(
            output.standard_error.contains(said),
            "{line:?}: {}",
            output.standard_error
        );
    }
}

#[test]
fn a_settings_screenshot_asks_for_that_window_and_writes_what_it_answers() {
    let folder = scratch_dir("settings-screenshot");
    let file = folder.path().join("snap.png");

    let (output, requests) = asked(
        &[
            "debug",
            "screenshot",
            &file.display().to_string(),
            "--settings",
        ],
        ControlReply::output("AQID".to_owned()),
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    assert_eq!(requests, [ControlRequest::SettingsScreenshot {}]);
    assert_eq!(std::fs::read(&file).unwrap(), [1, 2, 3]);
}

#[test]
fn an_update_naming_neither_or_both_methods_says_to_take_one() {
    for methods in [&[][..], &["--merge", "--rebase"]] {
        let line = [&["worktrees", "update", "w-89abcdef"], methods].concat();
        let said = run(&line, &[]).standard_error;
        assert!(
            said.contains("worktrees update takes one of --merge or --rebase"),
            "{said}"
        );
    }
}

#[test]
fn a_window_size_that_is_no_number_of_points_is_a_usage_error() {
    for size in [["inf", "600"], ["900", "0"], ["1e300", "600"]] {
        let line = ["window", "size", size[0], size[1]];
        assert_eq!(run(&line, &[]).status, 2, "{size:?}");
    }
}

#[test]
fn quitting_an_app_that_has_gone_succeeds_and_a_refusal_is_said() {
    assert!(run(&["quit"], &[]).succeeded());

    let (refused, requests) = asked(
        &["quit"],
        ControlReply::refused(ControlRefusal::AgentWorking {}),
    );

    assert_eq!(refused.status, 1);
    assert!(
        refused.standard_error.contains("--force goes ahead anyway"),
        "{}",
        refused.standard_error
    );
    assert_eq!(requests, [ControlRequest::Quit { force: false }]);
}

#[test]
fn a_screenshot_is_written_where_the_command_says_not_by_the_app() {
    let folder = scratch_dir("screenshot");
    let file = folder.path().join("snap.png");
    let pane = Uuid::new_v4();

    let (output, requests) = asked(
        &[
            "debug",
            "screenshot",
            &file.display().to_string(),
            "--pane",
            &pane.to_string(),
        ],
        ControlReply::output("AQID".to_owned()),
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    assert_eq!(std::fs::read(&file).unwrap(), [1, 2, 3]);
    let printed: serde_json::Value = serde_json::from_str(&output.standard_output).unwrap();
    assert_eq!(
        printed,
        serde_json::json!({ "path": file.display().to_string() })
    );
    assert_eq!(requests, [ControlRequest::Screenshot { pane: Some(pane) }]);
}

#[test]
fn a_screenshot_with_no_file_is_a_new_one_under_tmp_whose_path_is_printed() {
    let (output, _) = asked(
        &["debug", "screenshot"],
        ControlReply::output("AQID".to_owned()),
    );

    let printed: serde_json::Value = serde_json::from_str(&output.standard_output).unwrap();
    let path = printed["path"].as_str().unwrap_or_default().to_owned();
    let written = std::fs::read(&path);
    let _ = std::fs::remove_file(&path);
    assert!(output.succeeded(), "{}", output.standard_error);
    assert!(
        path.starts_with("/tmp/multishell-screenshot-") && path.ends_with(".png"),
        "{path}"
    );
    assert_eq!(written.unwrap(), [1, 2, 3]);
}

#[test]
fn an_answer_with_no_image_writes_no_file() {
    let folder = scratch_dir("screenshot");
    let file = folder.path().join("snap.png");

    let (output, _) = asked(
        &["debug", "screenshot", &file.display().to_string()],
        ControlReply::done(),
    );

    assert_eq!(output.status, 1);
    assert!(!file.exists());
}

#[test]
fn each_command_a_refusal_points_to_is_one_the_helper_parses() {
    let pane = Uuid::new_v4();
    let refusals = [
        ControlRefusal::ActionNotFound {
            name: "Serve".to_owned(),
        },
        ControlRefusal::NoGroups {
            id: "w-0123abcd".into(),
        },
        ControlRefusal::NoHiddenWorktrees {
            id: "p-0123abcd".into(),
        },
        ControlRefusal::NoPane { id: pane },
        ControlRefusal::NoProjectHolding {
            path: "/src".to_owned(),
        },
        ControlRefusal::NoRecipient {
            id: "w-0123abcd".into(),
        },
        ControlRefusal::NoReviewTab {
            path: "a.swift".to_owned(),
        },
        ControlRefusal::NoSetting {
            key: "x".to_owned(),
        },
        ControlRefusal::NoTab { id: pane },
        ControlRefusal::TabNotShown { id: pane },
        ControlRefusal::NoWorktree {
            id: "w-00000000".into(),
        },
        ControlRefusal::WindowInFullScreen {},
        ControlRefusal::DebugToolsOff {},
        ControlRefusal::FilesPanelListsNoFiles {},
        ControlRefusal::NoFilesFolder {
            path: "src".to_owned(),
        },
        ControlRefusal::NoFindBar { id: pane },
        ControlRefusal::NoFindText { id: pane },
        ControlRefusal::NoKey {
            name: "f13".to_owned(),
        },
        ControlRefusal::NoMenuItem {
            path: "x".to_owned(),
        },
        ControlRefusal::NoProject {
            id: "p-00000000".into(),
        },
        ControlRefusal::NoSplit {
            id: pane,
            path: vec![1],
        },
        ControlRefusal::NothingToHandoff {
            page: ServicePage::CiRuns,
            id: "w-0123abcd".into(),
        },
        ControlRefusal::PaneNotLive { id: pane },
        ControlRefusal::WorktreeNotRemovable {
            id: "w-00000000".into(),
        },
    ];
    let placeholder = |word: &str| match word {
        "PROJECT_ID" => "p-0123abcd".into(),
        "WORKTREE_ID" => "w-0123abcd".into(),
        other => other.to_owned(),
    };
    for refusal in refusals {
        let (said, _) = asked(&["info"], ControlReply::refused(refusal.clone()));
        let pointed: Vec<&str> = said.standard_error.split('`').skip(1).step_by(2).collect();
        assert!(!pointed.is_empty(), "{refusal:?} names no command");

        for command in pointed {
            let words: Vec<String> = command.split(' ').map(placeholder).collect();
            assert_eq!(words[0], "multishell", "{command}");
            let arguments: Vec<&str> = words[1..].iter().map(String::as_str).collect();
            let (output, _) = asked(&arguments, described_in(WORKTREE));

            assert!(output.succeeded(), "{command}: {}", output.standard_error);
        }
    }
}
