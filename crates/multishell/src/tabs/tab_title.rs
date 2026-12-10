//! What a tab is called: the user's name for it, else what its program last
//! titled itself, as the strip draws it. See tabs-and-groups/tab-strip.md.

use unicode_segmentation::UnicodeSegmentation;

use super::worktree_tabs::Tab;
use crate::words::t;

/// Claude Code's `✳` and Gemini CLI 0.66's `✋ ⏲ ◇ ✦`, matched by first scalar
/// so an emoji form's variation selector rides along.
const STATUS_GLYPHS: [char; 5] = ['✳', '✋', '⏲', '◇', '✦'];
/// Spinner frames: braille, and Claude Code 2.1.337's working `◐ ◑`.
const SPINNER_FRAMES: [std::ops::RangeInclusive<char>; 2] =
    ['\u{2800}'..='\u{28FF}', '\u{25D0}'..='\u{25D1}'];

/// The user's name, else the program's title, else the program's directory,
/// as a terminal titles an untitled pane; a tab with none of them is a shell.
pub(super) fn shown_title(
    tab: &Tab,
    reported_title: Option<&str>,
    directory: Option<&std::path::Path>,
) -> String {
    if let Some(custom) = tab.custom_title() {
        return custom.to_owned();
    }
    if let Some(reported) = reported_title {
        return shown_reported_title(reported).to_owned();
    }
    directory.map_or_else(|| t!("tab-shell"), |path| path.display().to_string())
}

/// Without its leading status glyph and trailing blanks. The worktree-relative
/// form comes with worktrees.
fn shown_reported_title(reported: &str) -> &str {
    without_status_glyph(without_trailing_blanks(reported))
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

    use super::*;
    use crate::tabs::worktree_tabs::WorktreeTabs;

    fn shown(title: &str) -> &str {
        shown_reported_title(title)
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
        let mut tabs = WorktreeTabs::default();
        let id = tabs.open_tab();
        let tab = tabs.tab(id).unwrap().clone();
        let directory = Some(Path::new("/srv/app"));
        assert_eq!(shown_title(&tab, Some("✳ make"), directory), "make");
        assert_eq!(shown_title(&tab, None, directory), "/srv/app");
        assert_eq!(shown_title(&tab, None, None), t!("tab-shell"));
        tabs.set_custom_title(id, "Mine");
        let named = tabs.tab(id).unwrap();
        assert_eq!(shown_title(named, Some("make"), directory), "Mine");
    }
}
