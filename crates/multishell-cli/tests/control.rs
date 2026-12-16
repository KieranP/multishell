//! The built `multishell` asking a stand-in app: what each command line asks,
//! and what it says of a refusal or of no answer.
#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod support;

use multishell_core::shared::cycle_direction::CycleDirection;
use multishell_core::shared::files_panel::ServicePage;
use multishell_core::shared::layout::ProjectPlacement;
use multishell_daemon::control::{
    ControlRefusal, ControlReply, ControlRequest, FindBarAction, NewTabOrder, ResizablePanel,
    WorktreeUpdateOrder, wire_uuid,
};
use multishell_daemon::worktrees::UpdateMethod;
use multishell_test_support::scratch::scratch_dir;
use support::{Listener, run, run_with_input};
use uuid::Uuid;

const CONTROL_SOCKET: &str = "MULTISHELL_CONTROL_SOCKET";

fn asked(line: &[&str], reply: ControlReply) -> (support::Run, Vec<ControlRequest>) {
    let app = Listener::new(Some(reply));
    let socket = app.path_text();
    let output = run(line, &[(CONTROL_SOCKET, &socket)]);
    let requests = app
        .lines_up_to_a_barrier()
        .iter()
        .map(|line| ControlRequest::parse(line).expect("a request"))
        .collect();
    (output, requests)
}

#[test]
fn each_command_asks_for_what_its_words_say() {
    let id = Uuid::new_v4();
    let id_text = id.to_string();
    let update = |method, force, allows_rewriting_pushed_branch| ControlRequest::UpdateWorktree {
        order: WorktreeUpdateOrder {
            worktree_id: "w-89abcdef".to_owned(),
            method,
            force,
            allows_rewriting_pushed_branch,
        },
    };
    let run_action = |name: &str, restart, force| ControlRequest::RunAction {
        worktree: "w-89abcdef".to_owned(),
        name: name.to_owned(),
        restart,
        force,
    };
    let lines: [(&[&str], ControlRequest); 64] = [
        (
            &["actions", "list", "w-89abcdef"],
            ControlRequest::ListActions {
                worktree: "w-89abcdef".to_owned(),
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
                id: "p-89abcdef".to_owned(),
                force: false,
            },
        ),
        (
            &["projects", "remove", "p-89abcdef", "--force"],
            ControlRequest::RemoveProject {
                id: "p-89abcdef".to_owned(),
                force: true,
            },
        ),
        (
            &["projects", "move", "p-89abcdef", "--before", "p-01234567"],
            ControlRequest::MoveProject {
                id: "p-89abcdef".to_owned(),
                placement: ProjectPlacement::Above,
                anchor: "p-01234567".to_owned(),
            },
        ),
        (
            &["projects", "move", "p-89abcdef", "--after", "p-01234567"],
            ControlRequest::MoveProject {
                id: "p-89abcdef".to_owned(),
                placement: ProjectPlacement::Below,
                anchor: "p-01234567".to_owned(),
            },
        ),
        (
            &["projects", "expand", "p-89abcdef"],
            ControlRequest::SetProjectExpanded {
                id: "p-89abcdef".to_owned(),
                expanded: true,
            },
        ),
        (
            &["projects", "collapse", "p-89abcdef"],
            ControlRequest::SetProjectExpanded {
                id: "p-89abcdef".to_owned(),
                expanded: false,
            },
        ),
        (
            &["projects", "expand-hidden", "p-89abcdef"],
            ControlRequest::SetHiddenSectionExpanded {
                id: "p-89abcdef".to_owned(),
                expanded: true,
            },
        ),
        (
            &["projects", "collapse-hidden", "p-89abcdef"],
            ControlRequest::SetHiddenSectionExpanded {
                id: "p-89abcdef".to_owned(),
                expanded: false,
            },
        ),
        (
            &["projects", "refresh", "p-89abcdef"],
            ControlRequest::RefreshProject {
                id: "p-89abcdef".to_owned(),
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
                    worktree_id: "w-89abcdef".to_owned(),
                    agent_id: Some("claude".to_owned()),
                    task: Some("Fix it".to_owned()),
                    command: None,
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
                worktree: Some("w-89abcdef".to_owned()),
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
                id: "w-89abcdef".to_owned(),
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
                worktree: "w-89abcdef".to_owned(),
            },
        ),
        (
            &["tabs", "open-file", "w-89abcdef", "src/main.rs"],
            ControlRequest::OpenFileTab {
                worktree: "w-89abcdef".to_owned(),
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
                worktree: Some("w-89abcdef".to_owned()),
            },
        ),
        (
            &["debug", "services", "clear"],
            ControlRequest::StandInServices { json: None },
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
    assert_eq!(order.worktree_id, "w-0123abcd");
    assert_eq!(
        order.command.as_deref(),
        Some(&["npm".to_owned(), "run".to_owned(), "--watch".to_owned()][..])
    );
    assert_eq!(order.agent_id, None);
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
    let app = Listener::answering(vec![
        ControlReply::refused(ControlRefusal::FileTabNotRead { id: tab }),
        ControlReply::refused(ControlRefusal::FileTabNotRead { id: tab }),
        ControlReply::done(),
    ]);
    let socket = app.path_text();

    let output = run(
        &["tabs", "step", &tab.to_string(), "--next"],
        &[(CONTROL_SOCKET, &socket)],
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    assert_eq!(output.standard_output, "");
    let step = ControlRequest::StepToChange {
        tab,
        direction: CycleDirection::Next,
    };
    let asked: Vec<ControlRequest> = app
        .lines_up_to_a_barrier()
        .iter()
        .map(|line| ControlRequest::parse(line).expect("a request"))
        .collect();
    assert_eq!(asked, [step.clone(), step.clone(), step]);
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
        let app = Listener::answering(vec![not_read.clone(), described.clone()]);
        let socket = app.path_text();

        let output = run(
            &["tabs", "find", &tab.to_string(), option],
            &[(CONTROL_SOCKET, &socket)],
        );

        assert_eq!(output.status, status, "{option}: {}", output.standard_error);
        assert_eq!(app.lines_up_to_a_barrier().len(), asks, "{option}");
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
            format!(r#"{{"id":"{pane_text}","find":{bar}}}"#),
            serde_json::json!({ "pane": pane_text, "find": { "text": "-v", "total": 3, "selected": 0 } }),
        ),
        (
            &["--close"],
            FindBarAction::Close {},
            format!(r#"{{"id":"{pane_text}"}}"#),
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
    let pane = Uuid::new_v4().to_string();
    let described = r#"{"worktree":"w-89abcdef"}"#.to_owned();
    let app = Listener::answering(vec![ControlReply::output(described), ControlReply::done()]);
    let socket = app.path_text();

    let output = run(
        &["ui", "show", "ci"],
        &[(CONTROL_SOCKET, &socket), ("MULTISHELL_PANE_ID", &pane)],
    );

    assert!(output.succeeded(), "{}", output.standard_error);
    let lines = app.lines_up_to_a_barrier();
    assert_eq!(
        ControlRequest::parse(lines.last().unwrap()).expect("a request"),
        ControlRequest::ShowServicePage {
            page: ServicePage::CiRuns,
            worktree: Some("w-89abcdef".to_owned()),
        }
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
    let folder = tempfile::tempdir_in("/tmp").unwrap();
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
    let folder = tempfile::tempdir_in("/tmp").unwrap();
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
        ControlRefusal::NoHiddenWorktrees {
            id: "p-0123abcd".to_owned(),
        },
        ControlRefusal::NoPane { id: pane },
        ControlRefusal::NoSetting {
            key: "x".to_owned(),
        },
        ControlRefusal::NoTab { id: pane },
        ControlRefusal::TabNotShown { id: pane },
        ControlRefusal::NoWorktree {
            id: "w-00000000".to_owned(),
        },
        ControlRefusal::WindowInFullScreen {},
    ];
    let placeholder = |word: &str| match word {
        "PROJECT_ID" => "p-0123abcd".to_owned(),
        "WORKTREE_ID" => "w-0123abcd".to_owned(),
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
            let (output, _) = asked(&arguments, ControlReply::output("{}".to_owned()));

            assert!(output.succeeded(), "{command}: {}", output.standard_error);
        }
    }
}
