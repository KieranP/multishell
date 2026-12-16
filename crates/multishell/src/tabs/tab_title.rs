//! What a tab is called: the user's name for it, else what its program last
//! titled itself, as the strip draws it. See tabs-and-groups/tab-strip.md.

use std::path::Path;

use multishell_core::model::session::TerminalSession;
use multishell_core::model::tabs::TerminalTab;
use multishell_daemon::SessionSummary;
use unicode_segmentation::UnicodeSegmentation;

use crate::terminal;
use crate::words::t;

/// Claude Code's `✳` and Gemini CLI 0.66's `✋ ⏲ ◇ ✦`, matched by first scalar
/// so an emoji form's variation selector rides along.
const STATUS_GLYPHS: [char; 5] = ['✳', '✋', '⏲', '◇', '✦'];
/// Spinner frames: braille, and Claude Code 2.1.337's working `◐ ◑`.
const SPINNER_FRAMES: [std::ops::RangeInclusive<char>; 2] =
    ['\u{2800}'..='\u{28FF}', '\u{25D0}'..='\u{25D1}'];

/// What a shell writes in front of a directory cut to its last parts.
const ELIDED_PATH_START: &str = "…/";

/// Where the tab's worktree is, which a shell's directory title is read against.
#[derive(Clone, Copy, Debug)]
struct TitlePlace<'a> {
    worktree: &'a str,
    home: &'a str,
}

/// A pane's title wherever it is drawn: its tab's name where the user gave
/// one, else what the pane says of itself, else the title it was saved with.
pub(crate) fn pane_title(
    tab: &TerminalTab,
    saved: Option<&TerminalSession>,
    summary: Option<&SessionSummary>,
) -> String {
    let worktree = tab.worktree_id.to_string_lossy();
    let home = terminal::home_directory();
    let home = home.to_string_lossy();
    shown_title(
        tab.custom_title.as_deref(),
        reported_title(saved, summary),
        summary.and_then(|summary| summary.directory.as_deref()),
        Some(TitlePlace {
            worktree: &worktree,
            home: &home,
        }),
    )
}

/// `pane_title` with the program's own title as it came, for the command line.
pub(crate) fn raw_pane_title(
    tab: &TerminalTab,
    saved: Option<&TerminalSession>,
    summary: Option<&SessionSummary>,
) -> String {
    let directory = summary.and_then(|summary| summary.directory.as_deref());
    tab.custom_title
        .as_deref()
        .or(reported_title(saved, summary))
        .map_or_else(|| directory_or_shell(directory), str::to_owned)
}

/// An action's pane keeps the action's name over what the shell after it says.
fn reported_title<'a>(
    saved: Option<&'a TerminalSession>,
    summary: Option<&'a SessionSummary>,
) -> Option<&'a str> {
    let is_action = saved.is_some_and(|session| session.action_name.is_some());
    summary
        .filter(|_| !is_action)
        .and_then(|summary| summary.title.as_deref())
        .or(saved
            .map(|session| session.title.as_str())
            .filter(|title| !title.is_empty()))
}

fn directory_or_shell(directory: Option<&Path>) -> String {
    directory.map_or_else(|| t!("tab-shell"), |path| path.display().to_string())
}

/// The user's name, else the program's title, else the program's directory,
/// as a terminal titles an untitled pane; a tab with none of them is a shell.
fn shown_title(
    custom_title: Option<&str>,
    reported_title: Option<&str>,
    directory: Option<&Path>,
    place: Option<TitlePlace<'_>>,
) -> String {
    if let Some(custom) = custom_title {
        return custom.to_owned();
    }
    if let Some(reported) = reported_title {
        return shown_reported_title(reported, place);
    }
    directory_or_shell(directory)
}

/// Without its leading status glyph and trailing blanks, and a directory inside
/// the worktree relative to it: "Shell" at its root.
fn shown_reported_title(reported: &str, place: Option<TitlePlace<'_>>) -> String {
    let title = without_status_glyph(without_trailing_blanks(reported));
    match place.and_then(|place| relative_path(title, place)) {
        Some(relative) if relative.is_empty() => t!("tab-shell"),
        Some(relative) => relative,
        None => title.to_owned(),
    }
}

/// A shell's directory title relative to the worktree, empty at its root,
/// `None` outside it. Shells write it whole, from `~`, or as `…/` and the last parts.
fn relative_path(title: &str, place: TitlePlace<'_>) -> Option<String> {
    if let Some(elided) = title.strip_prefix(ELIDED_PATH_START) {
        return tail_after(&slash_separated(elided), &slash_separated(place.worktree));
    }
    let from_home = place
        .worktree
        .strip_prefix(place.home)
        .filter(|rest| rest.starts_with('/'))
        .map(|rest| format!("~{rest}"));
    for root in std::iter::once(place.worktree.to_owned()).chain(from_home) {
        if title == root {
            return Some(String::new());
        }
        if let Some(below) = title.strip_prefix(&format!("{root}/")) {
            return Some(below.to_owned());
        }
    }
    None
}

/// What follows the worktree's own last parts in a title cut to its end,
/// matching as many of them as the title still holds.
fn tail_after(shown: &[&str], worktree: &[&str]) -> Option<String> {
    (1..=shown.len().min(worktree.len()))
        .rev()
        .find(|&count| worktree[worktree.len() - count..] == shown[..count])
        .map(|count| shown[count..].join("/"))
}

fn slash_separated(path: &str) -> Vec<&str> {
    path.split('/').filter(|part| !part.is_empty()).collect()
}

/// Gemini pads its title to 80 characters; a title of nothing but blanks stays.
fn without_trailing_blanks(title: &str) -> &str {
    let trimmed = title.trim_end();
    if trimmed.is_empty() { title } else { trimmed }
}

fn without_status_glyph(title: &str) -> &str {
    let mut graphemes = title.graphemes(true);
    let Some(first) = graphemes.next() else {
        return title;
    };
    let rest = graphemes.as_str();
    let is_status_glyph = first.chars().next().is_some_and(|scalar| {
        STATUS_GLYPHS.contains(&scalar)
            || SPINNER_FRAMES.iter().any(|frames| frames.contains(&scalar))
    });
    if !is_status_glyph || !rest.starts_with(char::is_whitespace) {
        return title;
    }
    rest.trim_start()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::tabs::GroupId;
    use multishell_core::shared::id::SessionId;

    use super::*;

    const WORKTREE: &str = "/Users/me/Work/acme-worktrees/feat-auth";
    const PLACE: TitlePlace<'static> = TitlePlace {
        worktree: WORKTREE,
        home: "/Users/me",
    };

    fn shown(title: &str) -> String {
        shown_reported_title(title, None)
    }

    fn shown_in_worktree(title: &str) -> String {
        shown_reported_title(title, Some(PLACE))
    }

    #[test]
    fn a_shell_at_the_worktrees_root_reads_as_a_shell() {
        assert_eq!(shown_in_worktree(WORKTREE), t!("tab-shell"));
        assert_eq!(
            shown_in_worktree("~/Work/acme-worktrees/feat-auth"),
            t!("tab-shell")
        );
        assert_eq!(
            shown_in_worktree("…/Work/acme-worktrees/feat-auth"),
            t!("tab-shell")
        );
    }

    #[test]
    fn a_shell_below_the_worktree_names_its_folder_from_the_root() {
        assert_eq!(
            shown_in_worktree(&format!("{WORKTREE}/src/routes")),
            "src/routes"
        );
        assert_eq!(
            shown_in_worktree("~/Work/acme-worktrees/feat-auth/src"),
            "src"
        );
        assert_eq!(shown_in_worktree("…/feat-auth/src/routes"), "src/routes");
    }

    #[test]
    fn a_folder_starting_with_a_combining_mark_is_named_from_the_root_too() {
        assert_eq!(
            shown_in_worktree(&format!("{WORKTREE}/\u{0301}sub")),
            "\u{0301}sub"
        );
        assert_eq!(shown_in_worktree("…/feat-auth/\u{0301}sub"), "\u{0301}sub");
    }

    #[test]
    fn a_shell_outside_the_worktree_keeps_its_title() {
        assert_eq!(shown_in_worktree("~/Downloads"), "~/Downloads");
        let sibling = "/Users/me/Work/acme-worktrees/feat-auth-old";
        assert_eq!(shown_in_worktree(sibling), sibling);
        assert_eq!(shown_in_worktree("…/src/routes/api"), "…/src/routes/api");
    }

    #[test]
    fn with_no_worktree_only_the_status_glyph_goes() {
        assert_eq!(shown("✳ /Users/me/x"), "/Users/me/x");
    }

    #[test]
    fn an_agents_status_glyph_is_dropped_from_the_front() {
        assert_eq!(shown("✳ Request authentication"), "Request authentication");
        assert_eq!(shown("⠋ Working on it"), "Working on it");
    }

    #[test]
    fn claude_codes_working_spinner_is_dropped_in_every_frame() {
        for frame in ["◐", "◑"] {
            assert_eq!(
                shown(&format!("{frame} App design review")),
                "App design review"
            );
        }
    }

    #[test]
    fn quarter_circles_claude_code_no_longer_draws_stay_in_the_title() {
        for frame in ["◒", "◓"] {
            let title = format!("{frame} App design review");
            assert_eq!(shown(&title), title);
        }
    }

    #[test]
    fn geminis_padded_title_loses_its_glyph_and_its_padding() {
        let padded = format!("◇  Ready (feat-auth){}", " ".repeat(60));
        assert_eq!(shown(&padded), "Ready (feat-auth)");
    }

    #[test]
    fn a_glyph_sent_in_its_emoji_form_is_dropped_too() {
        assert_eq!(
            shown("\u{270B}\u{FE0F}  Action Required"),
            "Action Required"
        );
    }

    #[test]
    fn a_glyph_with_no_space_after_it_is_part_of_the_title() {
        assert_eq!(shown("✳Request"), "✳Request");
    }

    #[test]
    fn a_title_that_is_only_a_glyph_is_kept() {
        assert_eq!(shown("✳ "), "✳");
    }

    #[test]
    fn a_blank_title_is_kept_as_it_came() {
        assert_eq!(shown("   "), "   ");
    }

    #[test]
    fn the_users_name_wins_then_the_programs_title_then_its_directory_then_shell() {
        let directory = Some(Path::new("/srv/app"));
        assert_eq!(shown_title(None, Some("✳ make"), directory, None), "make");
        assert_eq!(shown_title(None, None, directory, None), "/srv/app");
        assert_eq!(shown_title(None, None, None, None), t!("tab-shell"));
        assert_eq!(
            shown_title(Some("Mine"), Some("make"), directory, None),
            "Mine"
        );
    }

    #[test]
    fn the_command_line_gets_the_programs_title_raw_under_the_users_name() {
        let pane = SessionId::new();
        let mut tab = TerminalTab::with_session(WORKTREE.into(), GroupId::new(), pane);
        let summary = SessionSummary {
            title: Some("✳ Request authentication".to_owned()),
            ..SessionSummary::default()
        };
        let saved =
            |title: &str| TerminalSession::new(WORKTREE.into(), WORKTREE.into(), title.to_owned());
        assert_eq!(
            raw_pane_title(&tab, Some(&saved("zsh")), Some(&summary)),
            "✳ Request authentication"
        );
        assert_eq!(raw_pane_title(&tab, Some(&saved("zsh")), None), "zsh");
        assert_eq!(
            raw_pane_title(&tab, Some(&saved("")), None),
            t!("tab-shell")
        );
        tab.custom_title = Some("Mine".to_owned());
        assert_eq!(raw_pane_title(&tab, None, Some(&summary)), "Mine");
    }

    #[test]
    fn an_actions_tab_keeps_its_name_over_the_title_of_the_shell_after_it() {
        let pane = SessionId::new();
        let tab = TerminalTab::with_session(WORKTREE.into(), GroupId::new(), pane);
        let mut saved =
            TerminalSession::new(WORKTREE.into(), WORKTREE.into(), "Start Server".to_owned());
        let summary = SessionSummary {
            title: Some("~/src".to_owned()),
            ..SessionSummary::default()
        };

        saved.action_name = Some("Start Server".to_owned());
        assert_eq!(
            pane_title(&tab, Some(&saved), Some(&summary)),
            "Start Server"
        );
        saved.action_name = None;
        assert_eq!(pane_title(&tab, Some(&saved), Some(&summary)), "~/src");
    }
}
