//! Where wrapping text may break: a name kept to one line, a path only at its slashes.

use gpui::{App, Window};

use crate::appearance::Appearance;
use crate::text_width::{TextFace, line_width_in};

const WORD_JOINER: char = '\u{2060}';

/// `name` kept to one line of wrapping text where `fits` says one holds it;
/// a wider one breaks at its slashes and hyphens, not between two letters.
fn wrapping_name(name: &str, fits: impl Fn(&str) -> bool) -> String {
    if !fits(name) {
        return name.to_owned();
    }
    name.chars()
        .flat_map(|it| [Some(it), matches!(it, '/' | '-').then_some(WORD_JOINER)])
        .flatten()
        .collect()
}

/// As `wrapping_name`, for a name drawn in `face` at `size` with `room` across.
pub fn name_fitted_to(
    room: f32,
    name: &str,
    face: TextFace,
    size: f32,
    window: &Window,
    cx: &App,
) -> String {
    let ui_font_family = cx.global::<Appearance>().ui_font_family.clone();
    let width_of = line_width_in(window, ui_font_family);
    wrapping_name(name, |name| width_of(name, face, size) <= room)
}

/// A wrapped path breaks after a slash and never at a hyphen, mid-folder.
pub(crate) fn wrapping_paths_at_slashes(text: &str) -> String {
    const ZERO_WIDTH_SPACE: char = '\u{200b}';
    let mut marked = String::with_capacity(text.len());
    for character in text.chars() {
        marked.push(character);
        match character {
            '/' => marked.push(ZERO_WIDTH_SPACE),
            '-' => marked.push(WORD_JOINER),
            _ => {}
        }
    }
    marked
}

#[cfg(test)]
mod tests {
    use gpui::{IndentAdjustment, LineFragment, TestAppContext, font, px};

    use super::*;

    #[test]
    fn a_name_that_fits_a_line_is_kept_whole_and_a_wider_one_may_break() {
        assert_eq!(
            wrapping_name("fix/login-v2", |_| true),
            "fix/\u{2060}login-\u{2060}v2"
        );
        assert_eq!(wrapping_name("fix/login-v2", |_| false), "fix/login-v2");
    }

    #[test]
    fn a_wrapped_path_breaks_after_a_slash_and_not_at_a_folders_hyphen() {
        let path = wrapping_paths_at_slashes("/repos/widgets-worktrees/feature-tabs");
        let cx = TestAppContext::single();
        let first_line = cx.update(|cx| {
            let mut wrapper = cx
                .text_system()
                .line_wrapper(font(".SystemUIFont"), px(11.0));
            let fragments = [LineFragment::text(&path)];
            let first = wrapper
                .wrap_line(&fragments, px(220.0), IndentAdjustment::NoIndent)
                .next()
                .unwrap();
            path[..first.ix].to_owned()
        });
        assert_eq!(
            first_line.replace(['\u{200b}', '\u{2060}'], ""),
            "/repos/widgets-worktrees/"
        );
    }
}
