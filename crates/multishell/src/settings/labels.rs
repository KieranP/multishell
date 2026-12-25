//! What the sidebar names each page and part by, the tile behind its glyph,
//! and the words its search looks through.

use gpui::{Hsla, Rgba};
use multishell_core::model::settings::{SharedProjectSettings, ShortcutCommand};
use multishell_core::shared::text::folded_contains;
use multishell_ui::icons::Icon;

use super::location::{SettingsPage, SettingsScope, SettingsSection};
use super::shortcuts::command_title;
use crate::words::t;
use crate::worktrees::HookVariable;

pub(super) fn page_title(page: SettingsPage) -> String {
    match page {
        SettingsPage::Actions => t!("settings-actions"),
        SettingsPage::Agents => t!("label-agents"),
        SettingsPage::Appearance => t!("settings-appearance"),
        SettingsPage::General => t!("settings-general"),
        SettingsPage::Hooks => t!("settings-hooks"),
        SettingsPage::Integrations => t!("settings-integrations"),
        SettingsPage::Notifications => t!("settings-notifications"),
        SettingsPage::Shortcuts => t!("settings-shortcuts"),
        SettingsPage::Terminal => t!("settings-terminal"),
        SettingsPage::Worktrees => t!("settings-worktrees"),
    }
}

/// The sidebar row of a part of a split page; `None` for a whole page.
pub(super) fn part_title(section: SettingsSection) -> Option<String> {
    use SettingsSection as S;
    Some(match section {
        S::AgentHooks => t!("settings-agent-hooks"),
        S::AgentSettings => t!("settings-agent-settings"),
        S::HooksCreate => t!("hooks-create"),
        S::HooksDelete => t!("hooks-delete"),
        S::HooksEnvironment => t!("hooks-environment"),
        S::ShortcutsEdit => t!("settings-shortcuts-edit"),
        S::ShortcutsFile => t!("settings-shortcuts-file"),
        S::ShortcutsTerminal => t!("settings-shortcuts-terminal"),
        S::ShortcutsView => t!("settings-shortcuts-view"),
        S::WorktreesExisting => t!("settings-worktrees-existing"),
        S::WorktreesNew => t!("settings-worktrees-new"),
        S::Actions
        | S::Agents
        | S::Appearance
        | S::General
        | S::Integrations
        | S::Notifications
        | S::Terminal
        | S::Worktrees => return None,
    })
}

/// The window's title: the page, and the part where the page is split.
pub(crate) fn section_title(section: SettingsSection) -> String {
    let page = page_title(section.page());
    match part_title(section) {
        Some(part) => t!("settings-part-title", page = page, part = part),
        None => page,
    }
}

/// Each page its own colour, as System Settings colours its panes.
pub(super) fn tile_color(page: SettingsPage) -> Hsla {
    let (r, g, b) = match page {
        SettingsPage::Actions => (0.204, 0.659, 0.325),
        SettingsPage::Agents => (0.545, 0.361, 0.965),
        SettingsPage::Appearance => (0.039, 0.518, 1.0),
        SettingsPage::General => (0.557, 0.557, 0.576),
        SettingsPage::Hooks => (0.878, 0.659, 0.0),
        SettingsPage::Integrations => (0.078, 0.639, 0.639),
        SettingsPage::Notifications => (1.0, 0.231, 0.188),
        SettingsPage::Shortcuts => (0.204, 0.78, 0.349),
        SettingsPage::Terminal => (0.227, 0.227, 0.235),
        SettingsPage::Worktrees => (0.941, 0.541, 0.141),
    };
    Hsla::from(Rgba { r, g, b, a: 1.0 })
}

pub(crate) fn glyph(page: SettingsPage) -> Icon {
    match page {
        SettingsPage::Actions => Icon::SettingsActions,
        SettingsPage::Agents => Icon::SettingsAgents,
        SettingsPage::Appearance => Icon::SettingsAppearance,
        SettingsPage::General => Icon::SettingsGeneral,
        SettingsPage::Hooks => Icon::SettingsHooks,
        SettingsPage::Integrations => Icon::SettingsIntegrations,
        SettingsPage::Notifications => Icon::SettingsNotifications,
        SettingsPage::Shortcuts => Icon::SettingsShortcuts,
        SettingsPage::Terminal => Icon::SettingsTerminal,
        SettingsPage::Worktrees => Icon::SettingsWorktrees,
    }
}

/// Whether every word typed appears in one of `terms`, case and accents set
/// aside. Nothing typed matches every page.
fn matches(query: &str, terms: &[String]) -> bool {
    query
        .split_whitespace()
        .all(|word| terms.iter().any(|term| folded_contains(term, word)))
}

/// The pages a query leaves listed, every one while nothing is typed, their
/// words asked for only then.
pub(super) fn pages_matching(
    scope: &SettingsScope,
    query: &str,
    terms: impl Fn(SettingsPage) -> Vec<String>,
) -> Vec<SettingsPage> {
    let pages = SettingsPage::pages(scope);
    if query.is_empty() {
        return pages.to_vec();
    }
    pages
        .iter()
        .copied()
        .filter(|page| matches(query, &terms(*page)))
        .collect()
}

/// What the search looks through: the page's title, its parts' titles and
/// the labels of its rows. A row added to a page belongs here too.
pub(super) fn search_terms(page: SettingsPage, scope: &SettingsScope) -> Vec<String> {
    let parts = page.sections(scope).iter().filter_map(|it| part_title(*it));
    let rows = match scope {
        SettingsScope::AllProjects => all_projects_row_labels(page),
        SettingsScope::Project(_) => project_row_labels(page),
    };
    std::iter::once(page_title(page))
        .chain(parts)
        .chain(rows)
        .collect()
}

fn all_projects_row_labels(page: SettingsPage) -> Vec<String> {
    match page {
        SettingsPage::Agents => vec![
            t!("agents-section-preferred"),
            t!("agents-preferred-agent"),
            t!("label-command"),
            t!("agents-flags"),
            t!("agents-auto-start-tab"),
            t!("agents-auto-start-create"),
            t!("agents-auto-rename"),
            t!("agents-rename-agent"),
            t!("agents-rename-model"),
            t!("agents-rename-effort"),
            t!("agents-hooks-section"),
            t!("agents-command-line-tool"),
            t!("agents-helper-label"),
            t!("agents-install-helper"),
        ],
        SettingsPage::Appearance => vec![
            t!("appearance-section-theme"),
            t!("appearance-theme"),
            t!("appearance-theme-files"),
            t!("appearance-section-terminal"),
            t!("appearance-terminal-font"),
            t!("appearance-terminal-size"),
            t!("appearance-section-file-tabs"),
            t!("appearance-file-font"),
            t!("appearance-file-size"),
            t!("appearance-section-interface"),
            t!("appearance-ui-font"),
            t!("appearance-ui-size"),
        ],
        SettingsPage::General => vec![
            t!("general-section-editor"),
            t!("general-editor"),
            t!("label-command"),
            t!("general-section-files-panel"),
            t!("general-show-hidden-files"),
            t!("general-section-storage"),
            t!("general-state-file"),
        ],
        SettingsPage::Notifications => vec![
            t!("notifications-section-states"),
            t!("state-attention"),
            t!("state-error"),
            t!("state-done"),
        ],
        SettingsPage::Terminal => vec![
            t!("terminal-section-new-tabs"),
            t!("terminal-default-shell"),
            t!("terminal-path"),
            t!("terminal-section-first-terminal"),
            t!("terminal-open-on-select"),
            t!("terminal-open-on-create"),
        ],
        SettingsPage::Shortcuts => std::iter::once(t!("shortcuts-restore-defaults"))
            .chain(ShortcutCommand::ALL.iter().map(|it| command_title(*it)))
            .collect(),
        SettingsPage::Worktrees => vec![
            t!("worktrees-section-creating"),
            t!("worktrees-path"),
            t!("worktrees-branch-prefix"),
            t!("worktrees-hook-timeout"),
            t!("worktrees-section-ports"),
            t!("worktrees-port-block-start"),
            t!("worktrees-port-block-size"),
            t!("worktrees-section-change-counts"),
            t!("worktrees-indicator"),
            t!("worktrees-diff-algorithm"),
            t!("worktrees-section-removing"),
            t!("worktrees-confirm-removal"),
            t!("worktrees-delete-branch"),
            t!("worktrees-trash-removed"),
            t!("worktrees-section-updating"),
            t!("worktrees-send-conflicts"),
        ],
        SettingsPage::Actions | SettingsPage::Hooks | SettingsPage::Integrations => Vec::new(),
    }
}

fn project_row_labels(page: SettingsPage) -> Vec<String> {
    match page {
        SettingsPage::Actions => vec![
            t!("actions-added-here"),
            t!("actions-column-command"),
            t!("actions-column-keys"),
            t!("actions-add"),
            t!(
                "inherited-from-file",
                file = SharedProjectSettings::FILE_NAME
            ),
        ],
        SettingsPage::Agents => vec![
            t!("agents-section-preferred"),
            t!("project-preferred-agent"),
            t!("project-flags"),
            t!("agents-auto-start-tab"),
            t!("agents-auto-start-create"),
        ],
        SettingsPage::General => vec![
            t!("project-repository"),
            t!("project-worktrees-label"),
            t!("project-table-sidebar"),
            t!("project-sort-worktrees"),
            t!("worktrees-active-first"),
            t!("project-icon-label"),
            t!("project-tint-label"),
            t!("action-export"),
            t!("action-remove-project"),
        ],
        SettingsPage::Hooks => vec![
            t!("hooks-pre-create"),
            t!("hooks-linked-paths"),
            t!("hooks-copied-paths"),
            t!("hooks-post-create"),
            t!("hooks-pre-delete"),
            t!("hooks-post-delete"),
        ]
        .into_iter()
        .chain(
            HookVariable::ALL
                .iter()
                .copied()
                .map(|it| it.name().to_owned()),
        )
        .collect(),
        SettingsPage::Integrations => vec![
            t!("integrations-github-label"),
            t!("integrations-circleci-label"),
        ],
        SettingsPage::Terminal => vec![
            t!("terminal-section-new-tabs"),
            t!("project-default-shell"),
            t!("terminal-section-first-terminal"),
            t!("terminal-open-on-select"),
            t!("terminal-open-on-create"),
        ],
        SettingsPage::Worktrees => vec![
            t!("project-table-new-worktrees"),
            t!("worktrees-path"),
            t!("worktrees-branch-prefix"),
            t!("project-default-branch"),
            t!("project-table-updating"),
            t!("worktrees-send-conflicts"),
        ],
        SettingsPage::Appearance | SettingsPage::Notifications | SettingsPage::Shortcuts => {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use multishell_core::model::project::ProjectId;

    fn terminal() -> Vec<String> {
        [
            "Terminal",
            "Default shell:",
            "Open a terminal when a worktree is created",
        ]
        .map(str::to_owned)
        .to_vec()
    }

    #[test]
    fn nothing_typed_matches_every_page() {
        assert!(matches("", &terminal()));
        assert!(matches("   ", &[]));
    }

    #[test]
    fn a_word_matches_inside_any_term_ignoring_case_and_accents() {
        assert!(matches("SHELL", &terminal()));
        assert!(matches("crÉated", &terminal()));
        assert!(!matches("theme", &terminal()));
    }

    #[test]
    fn every_word_typed_must_match_though_not_in_the_same_term() {
        assert!(matches("default created", &terminal()));
        assert!(!matches("default font", &terminal()));
    }

    #[test]
    fn the_sidebar_lists_every_page_until_something_is_typed_then_only_those_matching() {
        let terms = |page| match page {
            SettingsPage::Appearance => vec!["Theme".to_owned()],
            _ => vec!["Other".to_owned()],
        };
        let all = SettingsScope::AllProjects;
        assert_eq!(
            pages_matching(&all, "", terms),
            SettingsPage::pages(&all).to_vec()
        );
        assert_eq!(
            pages_matching(&all, "theme", terms),
            [SettingsPage::Appearance]
        );
    }

    #[test]
    fn a_page_is_found_by_a_row_on_it_and_by_its_parts_titles() {
        let all = SettingsScope::AllProjects;
        let found = |query| pages_matching(&all, query, |page| search_terms(page, &all));
        assert_eq!(found("diff algorithm"), [SettingsPage::Worktrees]);
        assert_eq!(found("rename model"), [SettingsPage::Agents]);
        assert_eq!(found("theme files"), [SettingsPage::Appearance]);
        assert_eq!(found("ui font"), [SettingsPage::Appearance]);
    }

    #[test]
    fn a_projects_actions_page_is_found_by_the_name_of_the_file_it_reads() {
        let project = SettingsScope::Project(ProjectId::new("/repos/demo"));
        let found = pages_matching(&project, "multishell.json", |page| {
            search_terms(page, &project)
        });
        assert_eq!(found, [SettingsPage::Actions]);
    }
}
