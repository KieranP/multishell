//! What a screen reader says for the rows and tabs the app draws by hand.

use multishell_core::shared::layout::TabPlacement;
use multishell_daemon::{LineKind, SessionState, WorkerSummary};
use multishell_git::ChangeKind;
use multishell_ui::components::find_bar::MatchCount;

use crate::agents::{
    BoardLane, PaneMark, nested_workers, occurrence_text, worker_count_text, worker_name,
};
use crate::git_state::line_counts::LineCounts;
use crate::quick_switcher::PATH_STEP;
use crate::words::t;

/// The parts there are, one after another.
pub(crate) fn parts_in_turn(parts: impl IntoIterator<Item = Option<String>>) -> String {
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    parts.join(", ")
}

/// A state's name, in a tooltip and when spoken; no state reads as idle.
pub(crate) fn state_name(state: Option<SessionState>) -> String {
    match state {
        None => t!("state-idle"),
        Some(SessionState::Running) => t!("state-running"),
        Some(SessionState::Waiting) => t!("state-attention"),
        Some(SessionState::Done) => t!("state-done"),
        Some(SessionState::Failed) => t!("state-error"),
    }
}

fn known_state_name(state: Option<SessionState>) -> Option<String> {
    state.is_some().then(|| state_name(state))
}

/// Whether a row or section that opens is open: one wording for every one.
pub(crate) fn disclosure(is_expanded: bool) -> String {
    if is_expanded {
        t!("spoken-expanded")
    } else {
        t!("spoken-collapsed")
    }
}

/// One of a set to pick from, such as a tint or a page of settings.
pub(crate) fn selectable(name: &str, is_selected: bool) -> String {
    if !is_selected {
        return name.to_owned();
    }
    let selected = t!("spoken-selected");
    t!("spoken-named", first = name, second = selected)
}

/// The agent a mark names, said only where the title does not already.
fn spoken_agent(agent_name: Option<&str>, title: &str) -> Option<String> {
    agent_name.filter(|name| *name != title).map(|name| {
        let agent = t!("spoken-agent");
        t!("spoken-named", first = name, second = agent)
    })
}

pub(crate) struct SpokenTab<'a> {
    pub(crate) title: &'a str,
    pub(crate) is_shown: bool,
    pub(crate) is_split: bool,
    pub(crate) state: Option<SessionState>,
    pub(crate) agent_name: Option<&'a str>,
}

pub(crate) fn terminal_tab(tab: SpokenTab<'_>) -> String {
    let mut parts = vec![t!("spoken-tab", title = tab.title)];
    parts.extend(spoken_agent(tab.agent_name, tab.title));
    if tab.is_shown {
        parts.push(t!("spoken-selected"));
    }
    if tab.is_split {
        parts.push(t!("spoken-split"));
    }
    parts.extend(known_state_name(tab.state));
    parts.join(", ")
}

/// A tab that shows a file, its change said as its glyph's dot colours it.
pub(crate) fn file_tab(title: &str, is_shown: bool, change: Option<ChangeKind>) -> String {
    let mut parts = vec![t!("spoken-file", name = title)];
    if is_shown {
        parts.push(t!("spoken-selected"));
    }
    parts.extend(change.map(status_change));
    parts.join(", ")
}

pub(crate) fn all_changes_tab(title: &str, is_shown: bool) -> String {
    let mut parts = vec![t!("spoken-tab", title = title)];
    if is_shown {
        parts.push(t!("spoken-selected"));
    }
    parts.join(", ")
}

fn status_change(change: ChangeKind) -> String {
    match change {
        ChangeKind::Added => t!("spoken-file-added"),
        ChangeKind::Deleted => t!("spoken-file-deleted"),
        ChangeKind::Modified => t!("spoken-file-modified"),
    }
}

pub(crate) struct SpokenFileRow<'a> {
    pub(crate) name: &'a str,
    /// The folder shown beside the name, where one is.
    pub(crate) folder: Option<&'a str>,
    /// Whether a folder is expanded, `None` for a file.
    pub(crate) is_expanded: Option<bool>,
    pub(crate) holds_changes: bool,
    pub(crate) is_selected: bool,
    pub(crate) change: Option<ChangeKind>,
    pub(crate) lines: Option<LineCounts>,
}

/// A file or folder in the Files panel, and a file's header in All changes.
pub(crate) fn file_row(row: SpokenFileRow<'_>) -> String {
    let mut parts = vec![match row.is_expanded {
        Some(_) => t!("spoken-folder", name = row.name),
        None => t!("spoken-file", name = row.name),
    }];
    parts.extend(in_folder(row.folder));
    if row.is_selected {
        parts.push(t!("spoken-selected"));
    }
    parts.extend(row.is_expanded.map(disclosure));
    if row.holds_changes {
        parts.push(t!("spoken-holds-changes"));
    }
    parts.extend(row.change.map(status_change));
    parts.extend(row.lines.and_then(line_counts));
    parts.join(", ")
}

/// A list's folder may keep the slash drawn after it.
fn in_folder(folder: Option<&str>) -> Option<String> {
    folder.map(|folder| t!("spoken-in-folder", folder = folder.trim_end_matches('/')))
}

/// A side with nothing is left out; `None` with nothing on either.
pub(crate) fn line_counts(counts: LineCounts) -> Option<String> {
    let mut parts = Vec::new();
    if counts.insertions > 0 {
        parts.push(t!("spoken-lines-added", count = counts.insertions));
    }
    if counts.deletions > 0 {
        parts.push(t!("spoken-lines-removed", count = counts.deletions));
    }
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// A file on the Search page, over its matching lines.
pub(crate) fn search_file(
    name: &str,
    folder: Option<&str>,
    is_expanded: bool,
    match_count: usize,
) -> String {
    let mut parts = vec![t!("spoken-file", name = name)];
    parts.extend(in_folder(folder));
    parts.push(disclosure(is_expanded));
    parts.push(t!("match-count", count = match_count));
    parts.join(", ")
}

/// A matching line on the Search page.
pub(crate) fn search_hit(line: usize, text: &str, is_selected: bool) -> String {
    let said = t!("spoken-line-text", line = line, text = text);
    selectable(&said, is_selected)
}

/// A line of a file tab: a changed one says what happened to it, and, where
/// the rows mark staging, `is_staged`.
pub(crate) fn file_line(
    kind: LineKind,
    number: u32,
    is_staged: Option<bool>,
    text: &str,
) -> String {
    let staging = is_staged.map(|is_staged| match is_staged {
        true => t!("spoken-staged"),
        false => t!("spoken-unstaged"),
    });
    match (kind, staging) {
        (LineKind::Context, _) => t!("spoken-line", line = number, text = text),
        (LineKind::Added, Some(staging)) => {
            t!(
                "spoken-line-added",
                staging = staging,
                line = number,
                text = text
            )
        }
        (LineKind::Added, None) => {
            t!("spoken-line-added-unmarked", line = number, text = text)
        }
        (LineKind::Removed, Some(staging)) => {
            t!(
                "spoken-line-removed",
                staging = staging,
                line = number,
                text = text
            )
        }
        (LineKind::Removed, None) => {
            t!("spoken-line-removed-unmarked", line = number, text = text)
        }
    }
}

/// The find bar's count, which draws as `2/7`.
pub(crate) fn match_count(count: MatchCount) -> String {
    match count.selected {
        Some(index) => t!("spoken-find-match", number = index + 1, count = count.total),
        None => t!("match-count", count = count.total),
    }
}

/// Said before a group's tabs are; nothing for a worktree's only group, as it
/// would be said before every tab.
pub(crate) fn tab_group(number: usize, count: usize, is_focused: bool) -> Option<String> {
    if count < 2 {
        return None;
    }
    let position = t!("spoken-tab-group", number = number, count = count);
    if !is_focused {
        return Some(position);
    }
    let focused = t!("spoken-focused");
    Some(format!("{position}, {focused}"))
}

/// The band a dragged tab makes a group of its own on.
pub(crate) fn new_tab_group_band(placement: TabPlacement) -> String {
    match placement {
        TabPlacement::Before => t!("spoken-new-tab-group-left"),
        TabPlacement::After => t!("spoken-new-tab-group-right"),
    }
}

pub(crate) struct SpokenProject<'a> {
    pub(crate) name: &'a str,
    pub(crate) is_expanded: bool,
    pub(crate) is_unavailable: bool,
    pub(crate) is_fetching: bool,
    pub(crate) state: Option<SessionState>,
    pub(crate) worktree_count: usize,
}

pub(crate) fn project(project: SpokenProject<'_>) -> String {
    let mut parts = vec![
        t!("spoken-project", name = project.name),
        disclosure(project.is_expanded),
        t!("count-worktrees", count = project.worktree_count),
    ];
    if project.is_unavailable {
        parts.push(t!("spoken-not-reachable"));
    }
    if project.is_fetching {
        parts.push(t!("spoken-fetching"));
    }
    parts.extend(known_state_name(project.state));
    parts.join(", ")
}

/// The Hidden row under a project's worktrees, its state while collapsed.
pub(crate) fn hidden_section(
    is_expanded: bool,
    worktree_count: usize,
    state: Option<SessionState>,
) -> String {
    let mut parts = vec![
        t!("spoken-hidden-section"),
        disclosure(is_expanded),
        t!("count-worktrees", count = worktree_count),
    ];
    parts.extend(known_state_name(state));
    parts.join(", ")
}

/// The Agents Dashboard row, with the counts it shows beside its name.
pub(crate) fn agents_dashboard(is_selected: bool, counts: &[(BoardLane, usize)]) -> String {
    let mut parts = vec![t!("label-agents-dashboard")];
    if is_selected {
        parts.push(t!("spoken-selected"));
    }
    let said = counts
        .iter()
        .filter(|(lane, _)| lane.header_state().is_some())
        .map(|&(lane, count)| {
            let lane = lane.title_in_sentence();
            t!("spoken-lane-count", count = count, lane = lane)
        });
    parts.extend(said);
    if counts.is_empty() {
        parts.push(t!("spoken-nothing-running"));
    }
    parts.join(", ")
}

pub(crate) struct SpokenWorktree<'a> {
    pub(crate) branch: &'a str,
    pub(crate) custom_name: Option<&'a str>,
    pub(crate) kind_in_sentence: String,
    pub(crate) is_selected: bool,
    pub(crate) state: Option<SessionState>,
    /// What runs on the row, or failed there, in its own words.
    pub(crate) running: Option<String>,
    pub(crate) failed: Option<String>,
    pub(crate) is_auto_renaming: bool,
    pub(crate) has_auto_rename_failed: bool,
    pub(crate) is_locked: bool,
    pub(crate) merged: Option<String>,
    pub(crate) git_summary: Option<String>,
    /// Its pull request and CI run.
    pub(crate) services: Option<String>,
    pub(crate) terminal_count: usize,
}

/// What a worktree row's glyphs mean, in drawing order; a renamed row reads
/// its name first and its branch after, the two lines it shows.
pub(crate) fn worktree(row: SpokenWorktree<'_>) -> String {
    let mut parts = vec![t!(
        "spoken-named",
        first = row.custom_name.unwrap_or(row.branch),
        second = row.kind_in_sentence
    )];
    if row.custom_name.is_some() {
        parts.push(t!("spoken-branch", branch = row.branch));
    }
    if row.is_selected {
        parts.push(t!("spoken-selected"));
    }
    parts.push(state_name(row.state));
    parts.extend(row.running);
    parts.extend(
        row.failed
            .map(|title| t!("spoken-operation-failed", title = title)),
    );
    if row.is_auto_renaming {
        parts.push(t!("spoken-auto-renaming"));
    }
    if row.has_auto_rename_failed {
        parts.push(t!("spoken-auto-rename-failed"));
    }
    if row.is_locked {
        parts.push(t!("spoken-locked"));
    }
    parts.extend(row.merged);
    parts.extend(row.git_summary);
    parts.extend(row.services);
    if row.terminal_count > 0 {
        parts.push(t!("count-terminals", count = row.terminal_count));
    }
    parts.join(", ")
}

pub(crate) struct SpokenPane<'a> {
    pub(crate) title: &'a str,
    pub(crate) agent_name: Option<&'a str>,
    /// Which pane of a split, and of how many.
    pub(crate) position: Option<(usize, usize)>,
    pub(crate) is_focused: bool,
    pub(crate) state: Option<SessionState>,
    pub(crate) workers: Option<String>,
    pub(crate) elapsed: Option<String>,
}

/// One pane of a split is not a tab, so only a whole tab is read as one.
pub(crate) fn pane(pane: SpokenPane<'_>) -> String {
    let mut parts = vec![match pane.position {
        None => t!("spoken-tab", title = pane.title),
        Some(_) => pane.title.to_owned(),
    }];
    parts.extend(spoken_agent(pane.agent_name, pane.title));
    parts.extend(pane.position.map(pane_position));
    if pane.is_focused {
        parts.push(t!("spoken-selected"));
    }
    parts.extend(known_state_name(pane.state));
    parts.extend(pane.workers);
    parts.extend(pane.elapsed.map(time_in_state));
    parts.join(", ")
}

/// Which pane of a split, and of how many.
fn pane_position((number, count): (usize, usize)) -> String {
    t!("spoken-pane-position", number = number, count = count)
}

fn time_in_state(elapsed: String) -> String {
    t!("spoken-elapsed", elapsed = elapsed)
}

pub(crate) struct SpokenCard<'a> {
    pub(crate) state: Option<SessionState>,
    pub(crate) project_name: &'a str,
    pub(crate) worktree_name: &'a str,
    pub(crate) git_summary: Option<String>,
    pub(crate) title: &'a str,
    pub(crate) mark: PaneMark<'a>,
    /// The agent at its prompt, else its shell.
    pub(crate) program_name: String,
    /// Which pane of a split, and of how many.
    pub(crate) position: Option<(usize, usize)>,
    pub(crate) workers: Option<String>,
    pub(crate) elapsed: Option<String>,
    pub(crate) message: Option<String>,
}

/// A card on the Agents Dashboard: its state and place before its title, as
/// those are what tell one card from the next.
pub(crate) fn board_card(card: SpokenCard<'_>) -> String {
    let mut parts = vec![
        state_name(card.state),
        t!(
            "spoken-named",
            first = card.project_name,
            second = card.worktree_name
        ),
    ];
    parts.extend(card.git_summary);
    parts.push(card.title.to_owned());
    let kind = match card.mark {
        PaneMark::Agent(_) => t!("spoken-agent"),
        PaneMark::Action => t!("spoken-action"),
        PaneMark::Shell => t!("spoken-shell"),
    };
    parts.push(t!("spoken-named", first = card.program_name, second = kind));
    parts.extend(card.position.map(pane_position));
    parts.extend(card.workers);
    parts.extend(card.elapsed.map(time_in_state));
    parts.extend(card.message);
    parts.join(", ")
}

/// The worker chip: how many, then each with its task, parent and failure. No
/// times, as each would need a clock to stay true.
pub(crate) fn workers(workers: &[WorkerSummary]) -> String {
    let mut parts = vec![worker_count_text(workers)];
    parts.extend(nested_workers(workers).into_iter().map(|placed| {
        let worker = placed.worker;
        let mut said = worker_name(worker);
        if let Some(occurrences) = occurrence_text(worker) {
            said = format!("{said} {occurrences}");
        }
        if let Some(description) = worker.description.as_deref() {
            said = t!(
                "spoken-worker-described",
                worker = said,
                description = description
            );
        }
        let parent = worker.parent.as_deref().filter(|_| placed.depth > 0);
        if let Some(parent) = workers.iter().find(|it| Some(&*it.id) == parent) {
            let parent = worker_name(parent);
            said = t!("spoken-worker-under", worker = said, parent = parent);
        }
        if worker.has_failed {
            said = t!("spoken-worker-failed", worker = said);
        }
        said
    }));
    parts.join(", ")
}

pub(crate) struct SpokenSwitcherRow<'a> {
    pub(crate) title: &'a str,
    pub(crate) location: &'a str,
    /// Which pane of a split, and of how many.
    pub(crate) position: Option<(usize, usize)>,
    pub(crate) state: Option<SessionState>,
    pub(crate) elapsed: Option<String>,
    pub(crate) is_checked: bool,
    pub(crate) shortcut: Option<&'a str>,
}

/// A quick switcher row, each step of its path an item of the list rather than
/// the mark between them read aloud.
pub(crate) fn switcher_row(row: SpokenSwitcherRow<'_>) -> String {
    let mut parts: Vec<String> = [row.title, row.location]
        .into_iter()
        .flat_map(|path| path.split(PATH_STEP))
        .map(str::trim)
        .filter(|step| !step.is_empty())
        .map(str::to_owned)
        .collect();
    parts.extend(row.position.map(pane_position));
    parts.extend(known_state_name(row.state));
    parts.extend(row.elapsed.map(time_in_state));
    if row.is_checked {
        parts.push(t!("spoken-checked"));
    }
    parts.extend(row.shortcut.map(str::to_owned));
    parts.join(", ")
}

/// A comment on the Review page, whole where its row cuts it.
pub(crate) fn review_comment(
    lines: &str,
    scope_note: Option<String>,
    state: String,
    text: &str,
    is_selected: bool,
) -> String {
    let mut parts = vec![lines.to_owned()];
    parts.extend(scope_note);
    parts.push(state);
    parts.push(text.to_owned());
    if is_selected {
        parts.push(t!("spoken-selected"));
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::sample_worker;

    #[test]
    fn a_shown_split_agent_tab_says_its_title_agent_selection_split_and_state() {
        let said = terminal_tab(SpokenTab {
            title: "build",
            is_shown: true,
            is_split: true,
            state: Some(SessionState::Waiting),
            agent_name: Some("Claude Code"),
        });
        assert_eq!(
            said,
            "build, tab, Claude Code, agent, selected, split, Waiting on you"
        );
    }

    #[test]
    fn one_of_a_set_says_its_name_and_whether_it_is_the_one_chosen() {
        assert_eq!(selectable("Red", false), "Red");
        assert_eq!(selectable("Red", true), "Red, selected");
    }

    #[test]
    fn a_matching_line_says_its_number_its_text_and_whether_it_is_the_one_selected() {
        assert_eq!(search_hit(12, "let x = 1;", false), "Line 12, let x = 1;");
        assert_eq!(
            search_hit(12, "let x = 1;", true),
            "Line 12, let x = 1;, selected"
        );
    }

    #[test]
    fn a_file_tab_says_its_file_whether_it_is_shown_and_its_change() {
        let said = |is_shown, change| file_tab("a.rs", is_shown, change);
        assert_eq!(said(false, None), "file a.rs");
        assert_eq!(
            said(true, Some(ChangeKind::Added)),
            "file a.rs, selected, new file"
        );
        assert_eq!(said(false, Some(ChangeKind::Deleted)), "file a.rs, deleted");
        assert_eq!(
            said(false, Some(ChangeKind::Modified)),
            "file a.rs, modified"
        );
    }

    #[test]
    fn the_all_changes_tab_says_it_is_a_tab_and_whether_it_is_shown() {
        assert_eq!(all_changes_tab("All Changes", false), "All Changes, tab");
        assert_eq!(
            all_changes_tab("All Changes", true),
            "All Changes, tab, selected"
        );
    }

    #[test]
    fn a_folder_row_says_where_it_is_then_whether_it_is_open_and_what_it_holds() {
        let said = file_row(SpokenFileRow {
            name: "tabs",
            folder: Some("src/"),
            is_expanded: Some(false),
            holds_changes: true,
            is_selected: false,
            change: None,
            lines: None,
        });
        assert_eq!(said, "folder tabs, in src, collapsed, holds changes");
    }

    #[test]
    fn a_shown_file_row_says_it_is_selected_and_leaves_out_a_side_with_no_lines() {
        let said = file_row(SpokenFileRow {
            name: "a.rs",
            folder: None,
            is_expanded: None,
            holds_changes: false,
            is_selected: true,
            change: Some(ChangeKind::Added),
            lines: Some(LineCounts::new(3, 0)),
        });
        assert_eq!(said, "file a.rs, selected, new file, 3 lines added");
    }

    #[test]
    fn a_changed_line_says_its_staging_only_where_the_rows_mark_it() {
        let said = |kind, is_staged| file_line(kind, 21, is_staged, "x = 1");
        assert_eq!(said(LineKind::Context, Some(true)), "line 21: x = 1");
        assert_eq!(
            said(LineKind::Added, Some(true)),
            "Added, staged, line 21: x = 1"
        );
        assert_eq!(
            said(LineKind::Removed, Some(false)),
            "Removed, unstaged, was line 21: x = 1"
        );
        assert_eq!(said(LineKind::Removed, None), "Removed, was line 21: x = 1");
    }

    #[test]
    fn a_match_count_says_how_many_until_one_is_selected() {
        let said = |selected, total| match_count(MatchCount { selected, total });
        assert_eq!(said(None, 7), "7 matches");
        assert_eq!(said(Some(1), 7), "match 2 of 7");
    }

    #[test]
    fn a_group_says_its_position_only_beside_another_and_focus_only_where_it_is() {
        assert_eq!(tab_group(1, 1, true), None);
        assert_eq!(tab_group(1, 2, false).unwrap(), "Tab group 1 of 2");
        assert_eq!(tab_group(2, 2, true).unwrap(), "Tab group 2 of 2, focused");
    }

    #[test]
    fn a_collapsed_hidden_section_says_its_count_and_the_state_it_holds() {
        assert_eq!(
            hidden_section(false, 2, Some(SessionState::Waiting)),
            "Hidden worktrees, collapsed, 2 worktrees, Waiting on you"
        );
        assert_eq!(
            hidden_section(true, 1, None),
            "Hidden worktrees, expanded, 1 worktree"
        );
    }

    #[test]
    fn the_agents_dashboard_row_says_the_counts_it_shows_and_not_the_idle_one() {
        let counts = [
            (BoardLane::Waiting, 2),
            (BoardLane::Working, 1),
            (BoardLane::Done, 0),
            (BoardLane::Idle, 4),
        ];
        assert_eq!(
            agents_dashboard(true, &counts),
            "Agents Dashboard, selected, 2 waiting on you, 1 working, 0 done"
        );
        assert_eq!(
            agents_dashboard(false, &[]),
            "Agents Dashboard, nothing running"
        );
    }

    #[test]
    fn a_tab_titled_by_its_agent_does_not_say_the_agent_twice() {
        let said = terminal_tab(SpokenTab {
            title: "Codex",
            is_shown: false,
            is_split: false,
            state: None,
            agent_name: Some("Codex"),
        });
        assert_eq!(said, "Codex, tab");
    }

    #[test]
    fn a_collapsed_missing_project_being_fetched_says_each_before_its_dot() {
        let said = project(SpokenProject {
            name: "widgets",
            is_expanded: false,
            is_unavailable: true,
            is_fetching: true,
            state: Some(SessionState::Done),
            worktree_count: 1,
        });
        assert_eq!(
            said,
            "widgets, project, collapsed, 1 worktree, not reachable, fetching, Done"
        );
    }

    #[test]
    fn a_renamed_worktree_reads_its_name_then_its_branch_then_its_badges() {
        let said = worktree(SpokenWorktree {
            branch: "kp/search",
            custom_name: Some("Search"),
            kind_in_sentence: "linked worktree".to_owned(),
            is_selected: true,
            state: None,
            running: None,
            failed: Some("The post-create hook failed".to_owned()),
            is_auto_renaming: false,
            has_auto_rename_failed: false,
            is_locked: true,
            merged: None,
            git_summary: Some("+3 −1".to_owned()),
            services: Some("pull request 44, Draft".to_owned()),
            terminal_count: 2,
        });
        assert_eq!(
            said,
            "Search, linked worktree, branch kp/search, selected, Nothing running, \
             failed: The post-create hook failed, locked, +3 −1, \
             pull request 44, Draft, 2 terminals"
        );
    }

    #[test]
    fn a_split_pane_row_says_which_pane_it_is_and_not_that_it_is_a_tab() {
        let said = pane(SpokenPane {
            title: "zsh",
            agent_name: None,
            position: Some((2, 3)),
            is_focused: false,
            state: Some(SessionState::Running),
            workers: None,
            elapsed: Some("4m".to_owned()),
        });
        assert_eq!(said, "zsh, pane 2 of 3, Working, for 4m");
    }

    #[test]
    fn a_card_says_its_state_and_place_then_its_title_what_it_holds_and_its_message() {
        let card = |mark, program_name: &str| SpokenCard {
            state: Some(SessionState::Waiting),
            project_name: "widgets",
            worktree_name: "main",
            git_summary: Some("+4 −2".to_owned()),
            title: "Fix the build",
            mark,
            program_name: program_name.to_owned(),
            position: Some((1, 2)),
            workers: Some("1 subagent".to_owned()),
            elapsed: Some("4m".to_owned()),
            message: Some("Needs Bash".to_owned()),
        };
        assert_eq!(
            board_card(card(PaneMark::Agent("claude"), "Claude Code")),
            "Waiting on you, widgets, main, +4 −2, Fix the build, Claude Code, agent, \
             pane 1 of 2, 1 subagent, for 4m, Needs Bash"
        );
        assert!(board_card(card(PaneMark::Action, "zsh")).contains("zsh, action"));
    }

    #[test]
    fn an_idle_shells_card_says_nothing_of_what_it_does_not_have() {
        let said = board_card(SpokenCard {
            state: None,
            project_name: "widgets",
            worktree_name: "main",
            git_summary: None,
            title: "Shell",
            mark: PaneMark::Shell,
            program_name: "zsh".to_owned(),
            position: None,
            workers: None,
            elapsed: None,
            message: None,
        });
        assert_eq!(said, "Nothing running, widgets, main, Shell, zsh, shell");
    }

    #[test]
    fn the_worker_chip_says_each_worker_with_its_task_its_parent_and_its_failure() {
        let reviewer = WorkerSummary {
            name: Some("Reviewer".to_owned()),
            description: Some("Read the diff".to_owned()),
            ..sample_worker("review")
        };
        let angles = WorkerSummary {
            kind: Some("Explore".to_owned()),
            parent: Some("review".to_owned()),
            occurrences: 3,
            ..sample_worker("angles")
        };
        let failed = WorkerSummary {
            parent: Some("gone".to_owned()),
            has_failed: true,
            ..sample_worker("failed")
        };
        assert_eq!(
            workers(&[reviewer, angles, failed]),
            "4 subagents, 1 failed, Reviewer: Read the diff, \
             Explore ×3 under Reviewer, subagent failed"
        );
    }

    #[test]
    fn a_switcher_row_says_each_step_of_its_path_then_its_pane_state_and_wait() {
        let said = switcher_row(SpokenSwitcherRow {
            title: "demo › feat/search › Claude Code",
            location: "Fix the build",
            position: Some((2, 3)),
            state: Some(SessionState::Running),
            elapsed: Some("12m".to_owned()),
            is_checked: false,
            shortcut: None,
        });
        assert_eq!(
            said,
            "demo, feat/search, Claude Code, Fix the build, pane 2 of 3, Working, for 12m"
        );
    }

    #[test]
    fn a_command_row_says_its_menus_whether_it_is_checked_and_its_keys() {
        let said = switcher_row(SpokenSwitcherRow {
            title: "Show Hidden Files",
            location: "View › Files Panel",
            position: None,
            state: None,
            elapsed: None,
            is_checked: true,
            shortcut: Some("⇧⌘."),
        });
        assert_eq!(said, "Show Hidden Files, View, Files Panel, checked, ⇧⌘.");
    }
}
