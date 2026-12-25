//! One row of the quick switcher as everything it draws, where choosing it
//! goes, and the shorter forms its title gives way through.

use std::collections::BTreeSet;
use std::ops::Range;

use multishell_core::model::project::ProjectId;
use multishell_core::model::tabs::TabId;
use multishell_core::model::worktree::WorktreeId;
use multishell_core::shared::continuous_instant::ContinuousInstant;
use multishell_core::shared::id::PaneId;
use multishell_daemon::SessionState;
use multishell_git::WorktreeStatus;
use multishell_ui::components::branch_name::split_branch_name;
use multishell_ui::picker_glyphs::PickerGlyph;
use unicode_segmentation::UnicodeSegmentation;

use super::folding::character_count;

/// Between a path's steps, which matching takes as a break between words.
pub(crate) const PATH_STEP: char = '›';
/// What stands in for a branch's folders once the title is cut, as the
/// sidebar cuts one.
const ELIDED_FOLDERS: &str = "…/";

/// Where a row goes when chosen.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SwitcherTarget {
    AllChangesTab(TabId),
    /// A menu bar item, by its titles from the bar down.
    Command(Vec<String>),
    /// A file of the selected worktree, opened as a file tab.
    File {
        path: String,
        worktree: WorktreeId,
    },
    FileTab(TabId),
    /// A pane of a terminal tab, an agent's or a shell's.
    Pane(PaneId),
    Project(ProjectId),
    Worktree(WorktreeId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SwitcherRowKind {
    /// A pane with an agent at its prompt, by catalogue id.
    Agent(String),
    AllChangesTab,
    Command,
    File,
    FileTab,
    Project {
        glyph: PickerGlyph,
        tint: Option<usize>,
        is_missing: bool,
    },
    /// A pane with no agent at its prompt.
    Shell {
        is_action: bool,
    },
    Worktree,
}

impl SwitcherRowKind {
    /// As `ui switcher` prints it.
    pub(crate) fn command_name(&self) -> &'static str {
        match self {
            SwitcherRowKind::Agent(_) => "agent",
            SwitcherRowKind::AllChangesTab => "all-changes-tab",
            SwitcherRowKind::Command => "command",
            SwitcherRowKind::File => "file",
            SwitcherRowKind::FileTab => "file-tab",
            SwitcherRowKind::Project { .. } => "project",
            SwitcherRowKind::Shell { .. } => "shell",
            SwitcherRowKind::Worktree => "worktree",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SwitcherRow {
    pub(crate) target: SwitcherTarget,
    pub(crate) kind: SwitcherRowKind,
    /// A place's path from its project down, `billing › main › Claude Code`,
    /// or a file's or a command's name.
    pub(crate) title: String,
    /// Read after the title: an agent pane's own title, a project's folder,
    /// a file's folder, or a command's menu.
    pub(crate) location: String,
    /// The title's characters the typed text matched, which the row bolds.
    pub(crate) title_offsets: BTreeSet<usize>,
    /// Which pane of a split, counted from one, and of how many.
    pub(crate) position: Option<(usize, usize)>,
    /// Where the title names a worktree's branch, in characters, so its
    /// forms can shorten it.
    pub(crate) branch_span: Option<Range<usize>>,
    pub(crate) state: Option<SessionState>,
    /// When the pane entered its state, for how long an agent has waited.
    pub(crate) since: Option<ContinuousInstant>,
    pub(crate) status: Option<WorktreeStatus>,
    /// The keys a command's menu item carries.
    pub(crate) shortcut: Option<String>,
    pub(crate) is_checked: bool,
}

impl SwitcherRow {
    pub(crate) fn new(
        target: SwitcherTarget,
        kind: SwitcherRowKind,
        title: String,
        location: String,
    ) -> SwitcherRow {
        SwitcherRow {
            target,
            kind,
            title,
            location,
            title_offsets: BTreeSet::new(),
            position: None,
            branch_span: None,
            state: None,
            since: None,
            status: None,
            shortcut: None,
            is_checked: false,
        }
    }

    pub(crate) fn is_agent(&self) -> bool {
        matches!(self.kind, SwitcherRowKind::Agent(_))
    }

    /// The title whole, then with its branch's folders cut to `…/`, then
    /// without them; the row truncates the last.
    pub(crate) fn title_forms(&self) -> Vec<SwitcherTitle> {
        let whole = SwitcherTitle {
            text: self.title.clone(),
            matched_offsets: self.title_offsets.clone(),
        };
        let characters: Vec<&str> = self.title.graphemes(true).collect();
        let Some(span) = self
            .branch_span
            .clone()
            .filter(|span| span.end <= characters.len())
        else {
            return vec![whole];
        };
        let branch: String = characters[span.clone()].concat();
        let (folders, leaf) = split_branch_name(&branch);
        let folders = span.start..span.start + character_count(folders);
        if folders.is_empty() || folders.len() + character_count(leaf) != span.len() {
            return vec![whole];
        }
        vec![
            whole,
            self.form_replacing(&folders, ELIDED_FOLDERS, &characters),
            self.form_replacing(&folders, "", &characters),
        ]
    }

    fn form_replacing(
        &self,
        folders: &Range<usize>,
        replacement: &str,
        characters: &[&str],
    ) -> SwitcherTitle {
        let text = [
            characters[..folders.start].concat(),
            replacement.to_owned(),
            characters[folders.end..].concat(),
        ]
        .concat();
        let replacement_length = character_count(replacement);
        // The folders' last characters the replacement still draws, the `/` of `…/`.
        let kept_tail = replacement
            .graphemes(true)
            .rev()
            .zip(characters[folders.clone()].iter().rev())
            .take_while(|(drawn, cut)| drawn == *cut)
            .count();
        let matched_offsets = self
            .title_offsets
            .iter()
            .filter_map(|&offset| {
                if offset < folders.start {
                    return Some(offset);
                }
                if offset >= folders.end {
                    return Some(offset + replacement_length - folders.len());
                }
                let from_end = folders.end - offset;
                (from_end <= kept_tail).then(|| folders.start + replacement_length - from_end)
            })
            .collect();
        SwitcherTitle {
            text,
            matched_offsets,
        }
    }
}

/// A row's title in one of the forms it gives way through, the typed
/// letters' offsets moved to match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SwitcherTitle {
    pub(crate) text: String,
    pub(crate) matched_offsets: BTreeSet<usize>,
}

/// Steps joined with the path step between them.
pub(crate) fn path(steps: &[&str]) -> String {
    steps.join(&format!(" {PATH_STEP} "))
}

/// Where `branch` sits in a path that starts with `project`.
pub(crate) fn branch_span(branch: &str, project: &str) -> Range<usize> {
    let start = character_count(&path(&[project, ""]));
    start..start + character_count(branch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick_switcher::place_match::PlaceMatch;
    use crate::quick_switcher::query::SwitcherQuery;

    fn pane_row(title: &str, branch: &str, project: &str, text: &str) -> SwitcherRow {
        let mut row = SwitcherRow::new(
            SwitcherTarget::Pane(PaneId::new()),
            SwitcherRowKind::Agent("claude".to_owned()),
            title.to_owned(),
            String::new(),
        );
        row.branch_span = Some(branch_span(branch, project));
        if let Some(found) = PlaceMatch::new(&SwitcherQuery::new(text), title, "") {
            row.title_offsets = found.title_offsets;
        }
        row
    }

    fn texts(forms: &[SwitcherTitle]) -> Vec<&str> {
        forms.iter().map(|form| form.text.as_str()).collect()
    }

    #[test]
    fn a_title_gives_way_by_cutting_its_branchs_folders_then_dropping_them() {
        let row = pane_row(
            "demo › feature/sidebar-polish › Claude Code",
            "feature/sidebar-polish",
            "demo",
            "",
        );
        assert_eq!(
            texts(&row.title_forms()),
            [
                "demo › feature/sidebar-polish › Claude Code",
                "demo › …/sidebar-polish › Claude Code",
                "demo › sidebar-polish › Claude Code",
            ]
        );
    }

    #[test]
    fn a_branch_with_no_folder_has_one_form() {
        let row = pane_row("demo › main › Claude Code", "main", "demo", "");
        assert_eq!(texts(&row.title_forms()), ["demo › main › Claude Code"]);
    }

    #[test]
    fn the_matched_letters_move_with_each_form_and_a_cut_one_drops_out() {
        let row = pane_row(
            "demo › feature/sidebar-polish › Claude Code",
            "feature/sidebar-polish",
            "demo",
            "fpol",
        );
        let forms = row.title_forms();
        let bolded = |form: &SwitcherTitle| -> String {
            form.text
                .graphemes(true)
                .enumerate()
                .filter(|(offset, _)| form.matched_offsets.contains(offset))
                .map(|(_, letter)| letter)
                .collect()
        };
        assert_eq!(bolded(&forms[0]), "fpol");
        assert_eq!(bolded(&forms[1]), "pol");
        assert_eq!(bolded(&forms[2]), "pol");
    }

    #[test]
    fn the_slash_kept_in_the_cut_form_stays_bold_where_it_matched() {
        let row = pane_row("demo › fix/a", "fix/a", "demo", "/a");
        let forms = row.title_forms();
        assert_eq!(forms[1].text, "demo › …/a");
        assert_eq!(forms[1].matched_offsets, BTreeSet::from([8, 9]));
    }
}
