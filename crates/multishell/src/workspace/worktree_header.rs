//! The selected worktree's header: its project's icon, project › name, a
//! renamed worktree's branch, and its folder, which gives way first. Swift's
//! WorktreeHeader; its play button, menu and Files toggle land with their steps.

use std::path::Path;

use gpui::{AnyElement, FontWeight, SharedString, div, prelude::*, px, svg};

use crate::icons::Icon;
use crate::metrics::{HEADER_HEIGHT, Metrics, PANEL_SIDE_INSET};
use crate::sidebar::{DIMMED_PROJECT_ICON_OPACITY, project_icon, split_branch_name};
use crate::terminal::MONOSPACED_FAMILY;
use crate::text_width::{TextFace, TextWidth};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

/// Between the header's parts, as Swift's HStack spaced them.
const ITEM_GAP: f32 = 6.0;
/// The path's own gap before it, which goes with it when it hides.
const PATH_LEADING_INSET: f32 = 6.0;
/// What Swift's Spacer kept clear after the path.
const TRAILING_SPACE: f32 = 8.0;

/// What the header names.
pub(super) struct HeaderText {
    pub(super) project_name: String,
    pub(super) worktree_name: String,
    /// Set where the user renamed the worktree: the branch it is on.
    pub(super) branch_beside_custom_name: Option<String>,
    pub(super) path: String,
    pub(super) is_project_missing: bool,
    pub(super) icon_glyph: Icon,
    pub(super) icon_tint: Option<usize>,
}

/// How much of the folder's path the header draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PathFit {
    Whole,
    /// Cut at its start to this width.
    Truncated(f32),
    Hidden,
}

/// The path whole where it fits `room`, cut at its start down to `floor`
/// points, else hidden, as Swift's TruncatedOrHiddenText did. Each width
/// takes in the path's leading inset.
pub(super) fn path_fit(room: f32, path_width: f32, floor: f32) -> PathFit {
    if path_width <= room {
        PathFit::Whole
    } else if room >= floor {
        PathFit::Truncated(room)
    } else {
        PathFit::Hidden
    }
}

/// What the header's parts measure, each gap and inset taken in: the names
/// and everything else that never gives way, a renamed worktree's branch,
/// and the path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct HeaderWidths {
    pub(super) kept: f32,
    pub(super) branch: Option<f32>,
    pub(super) path: f32,
}

/// What the header draws of what gives way: the branch at its width, then the path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct HeaderFit {
    pub(super) branch: Option<f32>,
    pub(super) path: PathFit,
}

/// The names keep their room, a renamed worktree's branch takes what is left
/// before the path does, and the path takes the rest.
pub(super) fn header_fit(width: f32, widths: HeaderWidths, path_floor: f32) -> HeaderFit {
    let after_names = (width - widths.kept).max(0.0);
    let branch = widths.branch.map(|branch| branch.min(after_names));
    let room = after_names - branch.unwrap_or(0.0);
    HeaderFit {
        branch,
        path: path_fit(room, widths.path, path_floor),
    }
}

/// Below this the path hides: about eight letters at `size`, where less
/// reads as noise.
pub(super) fn truncated_path_floor(size: f32) -> f32 {
    size * 8.0
}

/// `path` with `home` shown as `~`, as the Swift app drew a local folder.
pub(super) fn abbreviated_path(path: &Path, home: Option<&Path>) -> String {
    let text = path.display().to_string();
    let Some(home) = home.filter(|home| home.parent().is_some()) else {
        return text;
    };
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => text,
    }
}

pub(super) fn worktree_header(
    text: HeaderText,
    width: f32,
    theme: &Theme,
    metrics: Metrics,
    width_of: TextWidth,
) -> AnyElement {
    let color = |key| theme.interface_color(key, InterfaceSection::Header);
    let name_size = metrics.branch_name();
    let caption = metrics.caption();
    let project_width = width_of(
        &text.project_name,
        TextFace::Interface(FontWeight::SEMIBOLD),
        metrics.body_size(),
    );
    let name_width = width_of(&text.worktree_name, TextFace::Monospaced, name_size);
    let widths = HeaderWidths {
        kept: 2.0 * PANEL_SIDE_INSET
            + metrics.project_icon_slot()
            + project_width
            + metrics.small()
            + name_width
            + ITEM_GAP * 5.0
            + TRAILING_SPACE,
        branch: text
            .branch_beside_custom_name
            .as_deref()
            .map(|branch| width_of(branch, TextFace::Monospaced, caption) + ITEM_GAP),
        path: width_of(&text.path, TextFace::Monospaced, caption) + PATH_LEADING_INSET,
    };
    let fit = header_fit(width, widths, truncated_path_floor(caption));

    let opacity = if text.is_project_missing {
        DIMMED_PROJECT_ICON_OPACITY
    } else {
        1.0
    };
    let name = if text.branch_beside_custom_name.is_some() {
        div()
            .flex_none()
            .text_color(color(InterfaceColorKey::Highlight))
            .child(SharedString::from(text.worktree_name))
    } else {
        let (prefix, leaf) = split_branch_name(&text.worktree_name);
        div()
            .flex_none()
            .flex()
            .flex_row()
            .child(
                div()
                    .text_color(color(InterfaceColorKey::TextTertiary))
                    .child(SharedString::from(prefix.to_owned())),
            )
            .child(
                div()
                    .text_color(color(InterfaceColorKey::Highlight))
                    .child(SharedString::from(leaf.to_owned())),
            )
    };
    let path = |shown: gpui::Div| {
        shown
            .pl(px(PATH_LEADING_INSET))
            .text_size(px(caption))
            .text_color(color(InterfaceColorKey::TextTertiary))
            .child(SharedString::from(text.path.clone()))
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(ITEM_GAP))
        .flex_none()
        .h(px(HEADER_HEIGHT))
        .px(px(PANEL_SIDE_INSET))
        .overflow_hidden()
        .whitespace_nowrap()
        .bg(color(InterfaceColorKey::Background))
        .child(project_icon(
            text.icon_glyph,
            opacity,
            text.is_project_missing,
            text.icon_tint,
            InterfaceSection::Header,
            theme,
            metrics,
        ))
        .child(
            div()
                .flex_none()
                .text_size(px(metrics.body_size()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(InterfaceColorKey::Text))
                .child(SharedString::from(text.project_name)),
        )
        .child(
            svg()
                .flex_none()
                .path(Icon::ChevronRight.path())
                .size(px(metrics.small()))
                .text_color(color(InterfaceColorKey::TextTertiary)),
        )
        .child(
            name.font_family(MONOSPACED_FAMILY)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(name_size)),
        )
        .children(
            text.branch_beside_custom_name
                .zip(fit.branch)
                .map(|(branch, room)| {
                    div()
                        .flex_none()
                        .max_w(px((room - ITEM_GAP).max(0.0)))
                        .overflow_hidden()
                        .text_ellipsis()
                        .font_family(MONOSPACED_FAMILY)
                        .text_size(px(caption))
                        .text_color(color(InterfaceColorKey::TextTertiary))
                        .child(SharedString::from(branch))
                }),
        )
        .children(
            match fit.path {
                PathFit::Whole => Some(path(div().flex_none())),
                PathFit::Truncated(room) => Some(path(
                    div()
                        .flex_none()
                        .w(px(room))
                        .overflow_hidden()
                        .text_ellipsis_start(),
                )),
                PathFit::Hidden => None,
            }
            .map(|path| path.font_family(MONOSPACED_FAMILY)),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_is_whole_where_it_fits_cut_at_its_start_to_the_floor_then_hidden() {
        assert_eq!(path_fit(300.0, 200.0, 80.0), PathFit::Whole);
        assert_eq!(path_fit(120.0, 200.0, 80.0), PathFit::Truncated(120.0));
        assert_eq!(path_fit(79.0, 200.0, 80.0), PathFit::Hidden);
    }

    fn widths(branch: Option<f32>) -> HeaderWidths {
        HeaderWidths {
            kept: 300.0,
            branch,
            path: 200.0,
        }
    }

    #[test]
    fn a_header_too_narrow_for_a_readable_path_draws_none_of_it() {
        assert_eq!(header_fit(370.0, widths(None), 88.0).path, PathFit::Hidden);
    }

    #[test]
    fn a_wide_header_draws_the_whole_path_after_the_names() {
        assert_eq!(header_fit(600.0, widths(None), 88.0).path, PathFit::Whole);
        assert_eq!(
            header_fit(450.0, widths(None), 88.0).path,
            PathFit::Truncated(150.0)
        );
    }

    #[test]
    fn a_renamed_worktrees_branch_keeps_its_whole_name_before_the_path_takes_room() {
        let fit = header_fit(500.0, widths(Some(100.0)), 88.0);
        assert_eq!(fit.branch, Some(100.0));
        assert_eq!(fit.path, PathFit::Truncated(100.0));
    }

    #[test]
    fn a_renamed_worktrees_long_branch_gives_way_before_the_names() {
        let fit = header_fit(350.0, widths(Some(100.0)), 88.0);
        assert_eq!(fit.branch, Some(50.0));
        assert_eq!(fit.path, PathFit::Hidden);
        assert_eq!(
            header_fit(250.0, widths(Some(100.0)), 88.0).branch,
            Some(0.0)
        );
    }

    #[test]
    fn the_hidden_path_floor_is_eight_letters_at_its_size() {
        assert_eq!(truncated_path_floor(11.0), 88.0);
    }

    #[test]
    fn a_folder_under_home_starts_with_a_tilde_and_others_stay_whole() {
        let home = Some(Path::new("/Users/ada"));
        assert_eq!(
            abbreviated_path(Path::new("/Users/ada/code/widgets"), home),
            "~/code/widgets"
        );
        assert_eq!(abbreviated_path(Path::new("/Users/ada"), home), "~");
        assert_eq!(
            abbreviated_path(Path::new("/Users/adam/code"), home),
            "/Users/adam/code"
        );
        assert_eq!(abbreviated_path(Path::new("/srv/code"), None), "/srv/code");
        assert_eq!(
            abbreviated_path(Path::new("/srv"), Some(Path::new("/"))),
            "/srv"
        );
    }
}
