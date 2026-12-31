//! What `ui switcher` prints: the sections and rows as the view draws them.

use multishell_core::shared::command_word::CommandWord;
use multishell_daemon::SessionState;
use multishell_daemon::control::ReportedState;
use serde_json::{Map, Value, json};

use super::results::SwitcherResults;
use super::scope::SwitcherScope;
use super::sections::SectionKind;

/// An idle row has no state, as the view draws none; its section says it.
pub(crate) fn switcher_listing(
    scope: SwitcherScope,
    text: &str,
    results: &SwitcherResults,
) -> Value {
    let sections: Vec<Value> = results
        .sections
        .iter()
        .map(|section| {
            let mut listed = Map::new();
            listed.insert("kind".to_owned(), json!(section.kind.word()));
            match &section.kind {
                SectionKind::Files(name) | SectionKind::ChangedFiles(name) => {
                    listed.insert("worktreeName".to_owned(), json!(name));
                }
                SectionKind::Agents(state) => {
                    let word = state.map_or(ReportedState::Idle.word(), SessionState::word);
                    listed.insert("state".to_owned(), json!(word));
                }
                _ => {}
            }
            let rows: Vec<Value> = section
                .rows
                .iter()
                .map(|row| {
                    let mut listed = Map::new();
                    listed.insert("kind".to_owned(), json!(row.kind.word()));
                    listed.insert("title".to_owned(), json!(row.title));
                    listed.insert("location".to_owned(), json!(row.location));
                    if let Some(state) = row.state {
                        listed.insert("state".to_owned(), json!(state.word()));
                    }
                    if let Some(shortcut) = &row.shortcut {
                        listed.insert("shortcut".to_owned(), json!(shortcut));
                    }
                    let is_selected = results.selection.as_ref() == Some(&row.target);
                    listed.insert("isSelected".to_owned(), json!(is_selected));
                    Value::Object(listed)
                })
                .collect();
            listed.insert("rows".to_owned(), Value::Array(rows));
            Value::Object(listed)
        })
        .collect();
    let mut listing = Map::new();
    listing.insert("scope".to_owned(), json!(scope.word()));
    listing.insert("text".to_owned(), json!(text));
    listing.insert("sections".to_owned(), Value::Array(sections));
    if let Some(reason) = results.empty_reason {
        listing.insert("emptyReason".to_owned(), json!(reason.word()));
    }
    Value::Object(listing)
}

#[cfg(test)]
mod tests {
    use multishell_core::model::worktree::WorktreeId;
    use multishell_core::shared::id::PaneId;

    use super::*;
    use crate::quick_switcher::results::{EmptyReason, SwitcherState};
    use crate::quick_switcher::rows::{SwitcherRow, SwitcherRowKind, SwitcherTarget};
    use crate::quick_switcher::sections::SwitcherSection;

    #[test]
    fn a_listing_names_each_section_and_row_by_kind_and_marks_the_selected_row() {
        let mut row = SwitcherRow::new(
            SwitcherTarget::Pane(PaneId::new()),
            SwitcherRowKind::Agent("codex".to_owned()),
            "widgets › main › Codex".to_owned(),
            "Fix the parser".to_owned(),
        );
        row.state = Some(SessionState::Waiting);
        let state = SwitcherState::new(SwitcherScope::All);
        let results = state.results(
            vec![SwitcherSection {
                kind: SectionKind::Waiting,
                rows: vec![row],
            }],
            EmptyReason::NothingToList,
        );
        assert_eq!(
            switcher_listing(SwitcherScope::All, "", &results),
            json!({
                "scope": "all",
                "text": "",
                "sections": [{
                    "kind": "waiting",
                    "rows": [{
                        "kind": "agent",
                        "title": "widgets › main › Codex",
                        "location": "Fix the parser",
                        "state": "attention",
                        "isSelected": true,
                    }],
                }],
            })
        );
    }

    #[test]
    fn an_agents_section_says_its_state_idle_too_and_an_idle_row_says_none() {
        let section = |state| {
            let mut row = SwitcherRow::new(
                SwitcherTarget::Pane(PaneId::new()),
                SwitcherRowKind::Agent("codex".to_owned()),
                "widgets › main › Codex".to_owned(),
                String::new(),
            );
            row.state = state;
            SwitcherSection {
                kind: SectionKind::Agents(state),
                rows: vec![row],
            }
        };
        let sections = [Some(SessionState::Done), None].map(section);
        let state = SwitcherState::new(SwitcherScope::Agents);
        let results = state.results(sections.into(), EmptyReason::NothingToList);

        let listing = switcher_listing(SwitcherScope::Agents, "", &results);

        assert_eq!(listing["sections"][0]["state"], "done");
        assert_eq!(listing["sections"][1]["state"], "idle");
        assert_eq!(listing["sections"][1]["rows"][0].get("state"), None);
    }

    #[test]
    fn a_files_section_names_its_worktree_and_a_command_row_its_shortcut() {
        let row = |target, kind, title: &str| {
            SwitcherRow::new(target, kind, title.to_owned(), String::new())
        };
        let file = row(
            SwitcherTarget::File {
                path: "a.rs".to_owned(),
                worktree: WorktreeId::new("/repos/widgets"),
            },
            SwitcherRowKind::File,
            "a.rs",
        );
        let mut command = row(
            SwitcherTarget::Command(vec!["Edit".to_owned(), "Find".to_owned()]),
            SwitcherRowKind::Command,
            "Find",
        );
        command.shortcut = Some("⌘F".to_owned());
        let section = |kind, row| SwitcherSection {
            kind,
            rows: vec![row],
        };
        let state = SwitcherState::new(SwitcherScope::All);
        let results = state.results(
            vec![
                section(SectionKind::Files("main".to_owned()), file.clone()),
                section(SectionKind::ChangedFiles(String::new()), file),
                section(SectionKind::Commands, command),
            ],
            EmptyReason::NothingToList,
        );

        let listing = switcher_listing(SwitcherScope::All, "f", &results);

        let file = json!({
            "kind": "file",
            "title": "a.rs",
            "location": "",
            "isSelected": true,
        });
        assert_eq!(
            listing["sections"],
            json!([
                { "kind": "files", "worktreeName": "main", "rows": [file] },
                { "kind": "changed-files", "worktreeName": "", "rows": [file] },
                {
                    "kind": "commands",
                    "rows": [{
                        "kind": "command",
                        "title": "Find",
                        "location": "",
                        "shortcut": "⌘F",
                        "isSelected": false,
                    }],
                },
            ])
        );
        assert_eq!(listing.get("emptyReason"), None);
    }

    #[test]
    fn an_empty_listing_says_why() {
        let state = SwitcherState::new(SwitcherScope::Files);
        let results = state.results(Vec::new(), EmptyReason::ReadingFiles);
        let listing = switcher_listing(SwitcherScope::Files, "lib", &results);
        assert_eq!(listing["emptyReason"], "reading-files");
        assert_eq!(listing["sections"], json!([]));
    }
}
