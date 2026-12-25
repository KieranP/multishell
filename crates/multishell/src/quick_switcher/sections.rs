//! What the switcher lists for its scope and text, from rows gathered in
//! sidebar order; see docs/design/quick-switcher/lists-and-matching.md.

use multishell_daemon::SessionState;

use super::query::SwitcherQuery;
use super::ranking::{by_since, is_waiting_agent, ranked};
use super::rows::SwitcherRow;
use super::scope::SwitcherScope;
use crate::agents::BoardLane;

const PLACES_IN_ALL: usize = 8;
const FILES_IN_ALL: usize = 5;
const COMMANDS_IN_ALL: usize = 4;
/// The most a Files search keeps, which the Files scope lists in full.
pub(crate) const FILES_KEPT: usize = 100;
/// The Agents scope's sections, most pressing first; `None` is Idle.
const AGENT_STATES: [Option<SessionState>; 5] = [
    Some(SessionState::Waiting),
    Some(SessionState::Failed),
    Some(SessionState::Running),
    Some(SessionState::Done),
    None,
];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SectionKind {
    /// Agents asking something of the user, longest wait first.
    Waiting,
    Recent,
    /// Agents, worktrees, tabs and projects matching the text.
    Places,
    /// Files of the selected worktree matching the text, by its name.
    Files(String),
    /// What changed in the selected worktree, by its name.
    ChangedFiles(String),
    Commands,
    Worktrees,
    Tabs,
    Agents(Option<SessionState>),
}

impl SectionKind {
    /// As `ui switcher` prints it.
    pub(crate) fn command_name(&self) -> &'static str {
        match self {
            SectionKind::Waiting => "waiting",
            SectionKind::Recent => "recent",
            SectionKind::Places => "places",
            SectionKind::Files(_) => "files",
            SectionKind::ChangedFiles(_) => "changed-files",
            SectionKind::Commands => "commands",
            SectionKind::Worktrees => "worktrees",
            SectionKind::Tabs => "tabs",
            SectionKind::Agents(_) => "agents",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SwitcherSection {
    pub(crate) kind: SectionKind,
    pub(crate) rows: Vec<SwitcherRow>,
}

/// The selected worktree's files for a list: its name and the rows.
pub(crate) struct FileRows {
    pub(crate) worktree_name: String,
    pub(crate) rows: Vec<SwitcherRow>,
}

/// Where the rows come from, each list in sidebar order and unmatched.
pub(crate) trait RowSource {
    /// Every pane and file or All changes tab, or only the agents' panes.
    fn tab_rows(&self, agents_only: bool) -> Vec<SwitcherRow>;
    fn worktree_rows(&self) -> Vec<SwitcherRow>;
    fn project_rows(&self) -> Vec<SwitcherRow>;
    /// The worktrees turned to last, newest first, the one in view left out.
    fn recent_rows(&self) -> Vec<SwitcherRow>;
    fn command_rows(&self) -> Vec<SwitcherRow>;
    /// The files the text names, or with none what changed, at most
    /// `limit`; `None` with no worktree selected.
    fn file_rows(&self, query: &SwitcherQuery, limit: usize) -> Option<FileRows>;
}

/// The sections with rows, in the order drawn.
pub(crate) fn sections(
    scope: SwitcherScope,
    query: &SwitcherQuery,
    source: &dyn RowSource,
) -> Vec<SwitcherSection> {
    let section = |kind, rows| SwitcherSection { kind, rows };
    let sections = match scope {
        SwitcherScope::All => all_sections(query, source),
        SwitcherScope::Agents => agent_sections(query, source),
        SwitcherScope::Worktrees => vec![section(
            SectionKind::Worktrees,
            ranked(source.worktree_rows(), query),
        )],
        SwitcherScope::Tabs => vec![section(
            SectionKind::Tabs,
            ranked(source.tab_rows(false), query),
        )],
        SwitcherScope::Files => file_sections(query, FILES_KEPT, source),
        SwitcherScope::Commands => vec![section(
            SectionKind::Commands,
            ranked(source.command_rows(), query),
        )],
    };
    sections
        .into_iter()
        .filter(|section| !section.rows.is_empty())
        .collect()
}

/// Empty, who is waiting and where the user was, else every worktree; typed,
/// places, then the selected worktree's files, then commands.
fn all_sections(query: &SwitcherQuery, source: &dyn RowSource) -> Vec<SwitcherSection> {
    if query.is_empty() {
        let waiting: Vec<SwitcherRow> = source
            .tab_rows(true)
            .into_iter()
            .filter(is_waiting_agent)
            .collect();
        let waiting = by_since(waiting, BoardLane::Waiting);
        let recent = source.recent_rows();
        if waiting.is_empty() && recent.is_empty() {
            return vec![SwitcherSection {
                kind: SectionKind::Worktrees,
                rows: source.worktree_rows(),
            }];
        }
        return vec![
            SwitcherSection {
                kind: SectionKind::Waiting,
                rows: waiting,
            },
            SwitcherSection {
                kind: SectionKind::Recent,
                rows: recent,
            },
        ];
    }
    let mut places = source.tab_rows(false);
    places.extend(source.worktree_rows());
    places.extend(source.project_rows());
    let mut places = ranked(places, query);
    places.truncate(PLACES_IN_ALL);
    let mut commands = ranked(source.command_rows(), query);
    commands.truncate(COMMANDS_IN_ALL);
    let mut sections = vec![SwitcherSection {
        kind: SectionKind::Places,
        rows: places,
    }];
    sections.extend(file_sections(query, FILES_IN_ALL, source));
    sections.push(SwitcherSection {
        kind: SectionKind::Commands,
        rows: commands,
    });
    sections
}

/// One section per state, most pressing first.
fn agent_sections(query: &SwitcherQuery, source: &dyn RowSource) -> Vec<SwitcherSection> {
    let listed = ranked(source.tab_rows(true), query);
    AGENT_STATES
        .into_iter()
        .map(|state| {
            let in_state: Vec<SwitcherRow> = listed
                .iter()
                .filter(|row| row.state == state)
                .cloned()
                .collect();
            let rows = if query.is_empty() {
                by_since(in_state, BoardLane::of(state))
            } else {
                in_state
            };
            SwitcherSection {
                kind: SectionKind::Agents(state),
                rows,
            }
        })
        .collect()
}

fn file_sections(
    query: &SwitcherQuery,
    limit: usize,
    source: &dyn RowSource,
) -> Vec<SwitcherSection> {
    let Some(files) = source.file_rows(query, limit) else {
        return Vec::new();
    };
    let kind = if query.is_empty() {
        SectionKind::ChangedFiles(files.worktree_name)
    } else {
        SectionKind::Files(files.worktree_name)
    };
    vec![SwitcherSection {
        kind,
        rows: files.rows,
    }]
}

#[cfg(test)]
mod tests {

    use multishell_core::model::worktree::WorktreeId;
    use multishell_core::shared::id::PaneId;

    use super::*;
    use crate::quick_switcher::rows::{SwitcherRowKind, SwitcherTarget};

    #[derive(Default)]
    struct Rows {
        tabs: Vec<SwitcherRow>,
        worktrees: Vec<SwitcherRow>,
        projects: Vec<SwitcherRow>,
        recent: Vec<SwitcherRow>,
        commands: Vec<SwitcherRow>,
        files: Option<(String, Vec<SwitcherRow>)>,
    }

    impl RowSource for Rows {
        fn tab_rows(&self, agents_only: bool) -> Vec<SwitcherRow> {
            self.tabs
                .iter()
                .filter(|row| !agents_only || row.is_agent())
                .cloned()
                .collect()
        }
        fn worktree_rows(&self) -> Vec<SwitcherRow> {
            self.worktrees.clone()
        }
        fn project_rows(&self) -> Vec<SwitcherRow> {
            self.projects.clone()
        }
        fn recent_rows(&self) -> Vec<SwitcherRow> {
            self.recent.clone()
        }
        fn command_rows(&self) -> Vec<SwitcherRow> {
            self.commands.clone()
        }
        fn file_rows(&self, _: &SwitcherQuery, limit: usize) -> Option<FileRows> {
            let (name, rows) = self.files.clone()?;
            Some(FileRows {
                worktree_name: name,
                rows: rows.into_iter().take(limit).collect(),
            })
        }
    }

    fn agent(title: &str, state: Option<SessionState>) -> SwitcherRow {
        let mut row = SwitcherRow::new(
            SwitcherTarget::Pane(PaneId::new()),
            SwitcherRowKind::Agent("claude".to_owned()),
            title.to_owned(),
            String::new(),
        );
        row.state = state;
        row
    }

    fn shell(title: &str) -> SwitcherRow {
        SwitcherRow::new(
            SwitcherTarget::Pane(PaneId::new()),
            SwitcherRowKind::Shell { is_action: false },
            title.to_owned(),
            String::new(),
        )
    }

    fn worktree(title: &str) -> SwitcherRow {
        SwitcherRow::new(
            SwitcherTarget::Worktree(WorktreeId::new(format!("/{title}"))),
            SwitcherRowKind::Worktree,
            title.to_owned(),
            String::new(),
        )
    }

    fn command(title: &str) -> SwitcherRow {
        SwitcherRow::new(
            SwitcherTarget::Command(vec!["View".to_owned(), title.to_owned()]),
            SwitcherRowKind::Command,
            title.to_owned(),
            "View".to_owned(),
        )
    }

    fn listed(scope: SwitcherScope, text: &str, rows: &Rows) -> Vec<(String, Vec<String>)> {
        sections(scope, &SwitcherQuery::new(text), rows)
            .into_iter()
            .map(|section| {
                let kind = match &section.kind {
                    SectionKind::Agents(state) => format!("agents {state:?}"),
                    kind => kind.command_name().to_owned(),
                };
                let titles = section.rows.into_iter().map(|row| row.title).collect();
                (kind, titles)
            })
            .collect()
    }

    fn entry(kind: &str, titles: &[&str]) -> (String, Vec<String>) {
        (
            kind.to_owned(),
            titles.iter().map(|it| (*it).to_owned()).collect(),
        )
    }

    #[test]
    fn all_with_no_text_lists_who_is_waiting_then_the_recent_worktrees() {
        let rows = Rows {
            tabs: vec![
                agent("a › Claude", Some(SessionState::Waiting)),
                agent("a › Codex", Some(SessionState::Running)),
                shell("a › zsh"),
            ],
            recent: vec![worktree("a › fix")],
            ..Rows::default()
        };
        assert_eq!(
            listed(SwitcherScope::All, "", &rows),
            [
                entry("waiting", &["a › Claude"]),
                entry("recent", &["a › fix"])
            ]
        );
    }

    #[test]
    fn all_with_no_text_and_nobody_waiting_or_recent_lists_every_worktree() {
        let rows = Rows {
            worktrees: vec![worktree("a › main"), worktree("b › main")],
            ..Rows::default()
        };
        assert_eq!(
            listed(SwitcherScope::All, "", &rows),
            [entry("worktrees", &["a › main", "b › main"])]
        );
    }

    #[test]
    fn all_with_text_lists_places_then_files_then_commands_each_cut_short() {
        let rows = Rows {
            worktrees: (0..10)
                .map(|n| worktree(&format!("a › split{n}")))
                .collect(),
            commands: (0..6).map(|n| command(&format!("Split {n}"))).collect(),
            files: Some((
                "main".to_owned(),
                (0..7)
                    .map(|n| {
                        crate::quick_switcher::file_matches::file_row(
                            &format!("split{n}.rs"),
                            &WorktreeId::new("/w"),
                        )
                    })
                    .collect(),
            )),
            ..Rows::default()
        };
        let sections = listed(SwitcherScope::All, "split", &rows);
        let counts: Vec<(&str, usize)> = sections
            .iter()
            .map(|(kind, titles)| (kind.as_str(), titles.len()))
            .collect();
        assert_eq!(counts, [("places", 8), ("files", 5), ("commands", 4)]);
    }

    #[test]
    fn the_agents_scope_lists_one_section_per_state_most_pressing_first_and_no_shells() {
        let rows = Rows {
            tabs: vec![
                agent("idle", None),
                agent("done", Some(SessionState::Done)),
                shell("zsh"),
                agent("failed", Some(SessionState::Failed)),
                agent("waiting", Some(SessionState::Waiting)),
            ],
            ..Rows::default()
        };
        assert_eq!(
            listed(SwitcherScope::Agents, "", &rows),
            [
                entry("agents Some(Waiting)", &["waiting"]),
                entry("agents Some(Failed)", &["failed"]),
                entry("agents Some(Done)", &["done"]),
                entry("agents None", &["idle"]),
            ]
        );
    }

    #[test]
    fn the_files_scope_with_no_text_lists_what_changed_and_with_text_what_matches() {
        let rows = Rows {
            files: Some((
                "main".to_owned(),
                vec![crate::quick_switcher::file_matches::file_row(
                    "lib.rs",
                    &WorktreeId::new("/w"),
                )],
            )),
            ..Rows::default()
        };
        assert_eq!(
            listed(SwitcherScope::Files, "", &rows)[0].0,
            "changed-files"
        );
        assert_eq!(listed(SwitcherScope::Files, "lib", &rows)[0].0, "files");
    }

    #[test]
    fn a_section_with_no_rows_is_left_out() {
        let rows = Rows {
            commands: vec![command("Quit")],
            ..Rows::default()
        };
        assert_eq!(
            listed(SwitcherScope::All, "quit", &rows),
            [entry("commands", &["Quit"])]
        );
    }
}
