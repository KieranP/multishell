//! The selected worktree's header: its project's icon, project › name, a
//! renamed worktree's branch, and its folder, which gives way first. Swift's
//! WorktreeHeader; its play button lands with step 21.

use std::path::Path;

use gpui::{AnyElement, FontWeight, SharedString, div, prelude::*, px, svg};

use crate::components::screen_reader::ScreenReaderText;
use crate::components::tooltip::WithTooltip;
use crate::icons::Icon;
use crate::metrics::{HEADER_HEIGHT, Metrics, PANEL_SIDE_INSET};
use crate::path_fit::{PathFit, path_fit, truncated_path_floor};
use crate::project_glyphs::ProjectGlyph;
use crate::sidebar::{
    BranchNameForm, DIMMED_PROJECT_ICON_OPACITY, branch_name_form, branch_name_text, project_icon,
};
use crate::terminal::MONOSPACED_FAMILY;
use crate::text_width::{TextFace, TextWidth};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

/// Between the header's parts, as Swift's HStack spaced them.
pub(super) const ITEM_GAP: f32 = 6.0;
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
    pub(super) icon_glyph: ProjectGlyph,
    pub(super) icon_tint: Option<usize>,
}

/// What the header's parts measure, gaps and insets in: what never gives way,
/// a renamed worktree's branch, and the path.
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

/// The widest form of `name` that `room` fits and the width it is drawn at.
/// A name the user gave is no branch, so a `/` in it parts nothing.
fn fitted_name(
    name: &str,
    is_branch: bool,
    room: f32,
    width_of: &dyn Fn(&str) -> f32,
) -> (BranchNameForm, f32) {
    let form = if is_branch {
        branch_name_form(name, room, width_of)
    } else {
        BranchNameForm::Leaf {
            leaf: name.to_owned(),
        }
    };
    let (prefix, leaf) = form.clone().into_drawn();
    let width = width_of(&format!("{}{leaf}", prefix.unwrap_or_default()));
    (form, width.min(room).max(0.0))
}

/// `path` with `home` shown as `~`, as the Swift app drew a local folder.
pub(crate) fn abbreviated_path(path: &Path, home: Option<&Path>) -> String {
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
    let monospaced = |size: f32| move |text: &str| width_of(text, TextFace::Monospaced, size);
    let before_name = 2.0 * PANEL_SIDE_INSET
        + metrics.project_icon_slot()
        + project_width
        + metrics.small()
        + ITEM_GAP * 5.0
        + TRAILING_SPACE;
    let name_room = (width - before_name).max(0.0);
    let is_branch = text.branch_beside_custom_name.is_none();
    let (name_form, name_width) = fitted_name(
        &text.worktree_name,
        is_branch,
        name_room,
        &monospaced(name_size),
    );
    let branch_beside = text.branch_beside_custom_name.map(|branch| {
        let room = (name_room - name_width - ITEM_GAP).max(0.0);
        let (form, drawn) = fitted_name(&branch, true, room, &monospaced(caption));
        (branch, form, drawn)
    });
    let widths = HeaderWidths {
        kept: before_name + name_width,
        branch: branch_beside.as_ref().map(|(_, _, drawn)| drawn + ITEM_GAP),
        path: width_of(&text.path, TextFace::Monospaced, caption) + PATH_LEADING_INSET,
    };
    let fit = header_fit(width, widths, truncated_path_floor(caption));

    let opacity = if text.is_project_missing {
        DIMMED_PROJECT_ICON_OPACITY
    } else {
        1.0
    };
    let tertiary = color(InterfaceColorKey::TextTertiary);
    let highlight = color(InterfaceColorKey::Highlight);
    let name = if !is_branch {
        div()
            .truncate()
            .font_family(MONOSPACED_FAMILY)
            .text_color(highlight)
            .child(SharedString::from(text.worktree_name.clone()))
    } else {
        branch_name_text(name_form, tertiary, highlight)
    };
    let path = |shown: gpui::Div| {
        shown
            .id("detail-header-path")
            .reads_as(text.path.clone())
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
                .id("detail-header-project")
                .reads_as(text.project_name.clone())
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
            name.id("detail-header-name")
                .reads_as(text.worktree_name.clone())
                .flex_none()
                .max_w(px(name_room))
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(name_size))
                .with_tooltip(text.worktree_name),
        )
        .children(
            branch_beside
                .zip(fit.branch)
                .map(|((branch, form, _), room)| {
                    branch_name_text(form, tertiary, tertiary)
                        .id("detail-header-branch")
                        .reads_as(branch.clone())
                        .flex_none()
                        .max_w(px((room - ITEM_GAP).max(0.0)))
                        .text_size(px(caption))
                        .with_tooltip(branch)
                }),
        )
        .children(
            fit.path
                .path_box()
                .map(|shown| path(shown).font_family(MONOSPACED_FAMILY)),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn drawn(name: &str, is_branch: bool, room: f32) -> (String, f32) {
        let width = |text: &str| text.chars().count() as f32;
        let (form, width) = fitted_name(name, is_branch, room, &width);
        let (prefix, leaf) = form.into_drawn();
        (format!("{}{leaf}", prefix.unwrap_or_default()), width)
    }

    #[test]
    fn a_slash_in_a_custom_name_parts_nothing_where_the_header_is_too_narrow_for_it() {
        let name = "API / auth rework";
        assert_eq!(drawn(name, false, 12.0), (name.to_owned(), 12.0));
    }

    #[test]
    fn a_branch_too_long_for_the_header_gives_up_its_prefix_before_its_leaf() {
        let fitted = |room| drawn("feature/sidebar", true, room);
        assert_eq!(fitted(15.0), ("feature/sidebar".to_owned(), 15.0));
        assert_eq!(fitted(14.0), ("…/sidebar".to_owned(), 9.0));
        assert_eq!(fitted(8.0), ("sidebar".to_owned(), 7.0));
        assert_eq!(fitted(5.0), ("sidebar".to_owned(), 5.0));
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
