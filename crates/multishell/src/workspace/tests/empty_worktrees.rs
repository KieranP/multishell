use super::*;
use multishell_daemon::HostAgents;

fn window_with_no_tabs() -> (TempDir, TestAppContext, WindowHandle<Workspace>) {
    let (folder, mut store) = store_with_one_project();
    store.set_opens_terminal_on_select(false);
    store.select_worktree(Some(&WorktreeId::new(REPOSITORY)));
    let (cx, window) = window_over(store);
    cx.run_until_parked();
    (folder, cx, window)
}

pub(super) fn hear_agents(installed: &[&str], cx: &mut App) {
    let agents = HostAgents {
        shell: PathBuf::from("/bin/zsh"),
        installed: installed.iter().map(|it| (*it).to_owned()).collect(),
        fallback_reason: None,
    };
    crate::agent_launch::hear_agents_for_test(None, agents, cx);
}

#[test]
fn a_worktree_with_no_tab_offers_each_agent_as_its_host_answers() {
    let (_folder, cx, window) = window_with_no_tabs();
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    assert!(visual.debug_bounds("new-shell-tab").is_some());
    assert_eq!(visual.debug_bounds("new-agent-tab-codex"), None);

    visual.update(|_, cx| hear_agents(&["claude", "codex"], cx));
    visual.run_until_parked();

    let claude = visual.debug_bounds("new-agent-tab-claude").unwrap();
    let codex = visual.debug_bounds("new-agent-tab-codex").unwrap();
    assert!(claude.right() < codex.left());
    visual.simulate_click(codex.center(), gpui::Modifiers::none());
    visual.run_until_parked();

    let agents = visual.update(|_, cx| {
        let workspace = saved_workspace(cx).unwrap();
        let worktree = WorktreeId::new(REPOSITORY);
        let sessions = workspace.sessions_in(&worktree);
        sessions.map(|it| it.agent_id.clone()).collect::<Vec<_>>()
    });
    assert_eq!(agents, [Some("codex".to_owned())]);
    assert_eq!(visual.debug_bounds("new-shell-tab"), None);
}

#[test]
fn a_worktree_with_no_tab_wraps_its_buttons_onto_more_lines() {
    let (_folder, cx, window) = window_with_no_tabs();
    let mut visual = VisualTestContext::from_window(window.into(), &cx);
    let offered = ["claude", "codex", "copilot", "gemini", "opencode"];
    visual.update(|_, cx| hear_agents(&offered, cx));
    visual.run_until_parked();

    let shell = visual.debug_bounds("new-shell-tab").unwrap();
    let last = visual.debug_bounds("new-agent-tab-opencode").unwrap();

    assert!(last.top() > shell.bottom(), "{last:?} under {shell:?}");
}
