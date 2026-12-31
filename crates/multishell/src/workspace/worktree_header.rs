//! The selected worktree's header: its project's icon, project › name, a renamed worktree's branch,
//! and its folder, which gives way first.

use gpui::{
    AnyElement, App, Context, Empty, FontWeight, SharedString, Window, div, prelude::*, px,
};
use multishell_core::model::worktree::{Worktree, WorktreeId};
use multishell_ui::appearance::Appearance;
use multishell_ui::components::branch_name::{branch_name_text, fitted_name};
use multishell_ui::components::breadcrumb_chevron::{breadcrumb_chevron, breadcrumb_chevron_width};
use multishell_ui::components::project_icon::{project_icon, project_icon_opacity};
use multishell_ui::components::screen_reader::ScreenReaderText;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::fonts::{MEDIUM_WEIGHT, MONOSPACED_FAMILY};
use multishell_ui::metrics::{HEADER_HEIGHT, Metrics, PANEL_SIDE_INSET};
use multishell_ui::path_fit::{PathFit, path_fit, truncated_path_floor};
use multishell_ui::picker_glyphs::{PickerGlyph, picker_glyph};
use multishell_ui::text_width::{TextFace, TextWidth, line_width_in};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::header_buttons::header_buttons_width;
use super::{Workspace, worktree_in_view};
use crate::abbreviated_path::{abbreviated_path, local_home_for};
use crate::account_folders::home_directory;
use crate::detail_cover::is_detail_covered;
use crate::project_actions::is_any_action_running;
use crate::workspace_state::saved_workspace;
use crate::{projects, shared_settings};

/// Between the header's parts.
pub(super) const ITEM_GAP: f32 = 6.0;
/// The path's own gap before it, which goes with it when it hides.
const PATH_LEADING_INSET: f32 = 6.0;
/// From the path to the header's buttons: a spacer 8 pt at its least, and the
/// gaps on both sides of it.
const SPACE_BEFORE_BUTTONS: f32 = 8.0 + 2.0 * ITEM_GAP;

/// All the header is drawn from while its menus are shut. The theme and the sizes are not
/// here: a change of either draws the whole window.
#[derive(PartialEq)]
pub(super) struct HeaderContent {
    pub(super) worktree: WorktreeId,
    text: HeaderText,
    width: f32,
    /// Whether it ends in the Files panel's toggle, as the panel is shut.
    pub(super) shows_toggle: bool,
    pub(super) is_action_running: bool,
}

/// What the header names.
#[derive(PartialEq)]
struct HeaderText {
    project_name: String,
    worktree_name: String,
    /// Set where the user renamed the worktree: the branch it is on.
    branch_beside_custom_name: Option<String>,
    path: String,
    is_project_unavailable: bool,
    icon_glyph: PickerGlyph,
    icon_tint: Option<usize>,
}

/// What the header's parts measure, gaps and insets in: what never gives way,
/// a renamed worktree's branch, and the path.
#[derive(Clone, Copy, Debug, PartialEq)]
struct HeaderWidths {
    kept: f32,
    branch: Option<f32>,
    path: f32,
}

/// What the header draws of what gives way: the branch at its width, then the path.
#[derive(Clone, Copy, Debug, PartialEq)]
struct HeaderFit {
    branch: Option<f32>,
    path: PathFit,
}

/// The names keep their room, a renamed worktree's branch takes what is left
/// before the path does, and the path takes the rest.
fn header_fit(width: f32, widths: HeaderWidths, path_floor: f32) -> HeaderFit {
    let after_names = (width - widths.kept).max(0.0);
    let branch = widths.branch.map(|branch| branch.min(after_names));
    let room = after_names - branch.unwrap_or(0.0);
    HeaderFit {
        branch,
        path: path_fit(room, widths.path, path_floor),
    }
}

/// The most the project and the worktree take of `room`: the shorter up to half, the longer
/// the rest.
fn name_rooms(room: f32, project_width: f32, name_width: f32) -> (f32, f32) {
    let half = room / 2.0;
    if project_width <= name_width {
        (half, room - project_width.min(half))
    } else {
        (room - name_width.min(half), half)
    }
}

fn worktree_header(
    text: &HeaderText,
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
    let beside_names = PANEL_SIDE_INSET
        + metrics.project_icon_slot()
        + breadcrumb_chevron_width(metrics.small())
        + ITEM_GAP * 4.0
        + SPACE_BEFORE_BUTTONS;
    let names_room = (width - beside_names).max(0.0);
    let whole_name_width = monospaced(name_size)(&text.worktree_name);
    let (project_room, name_room) = name_rooms(names_room, project_width, whole_name_width);
    let is_branch = text.branch_beside_custom_name.is_none();
    let (name_form, name_width) = fitted_name(
        &text.worktree_name,
        is_branch,
        name_room,
        &monospaced(name_size),
    );
    let names_width = project_width.min(project_room) + name_width;
    let branch_beside = text.branch_beside_custom_name.as_ref().map(|branch| {
        let room = (names_room - names_width - ITEM_GAP).max(0.0);
        let (form, drawn) = fitted_name(branch, true, room, &monospaced(caption));
        (branch, form, drawn)
    });
    let widths = HeaderWidths {
        kept: beside_names + names_width,
        branch: branch_beside.as_ref().map(|(_, _, drawn)| drawn + ITEM_GAP),
        path: width_of(&text.path, TextFace::Monospaced, caption) + PATH_LEADING_INSET,
    };
    let fit = header_fit(width, widths, truncated_path_floor(caption));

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
        .pl(px(PANEL_SIDE_INSET))
        .pr(px(SPACE_BEFORE_BUTTONS))
        .overflow_hidden()
        .whitespace_nowrap()
        .bg(color(InterfaceColorKey::Background))
        .child(project_icon(
            text.icon_glyph,
            project_icon_opacity(text.is_project_unavailable),
            text.is_project_unavailable,
            text.icon_tint,
            InterfaceSection::Header,
            theme,
            metrics,
        ))
        .child(
            div()
                .id("detail-header-project")
                .debug_selector(|| "detail-header-project".to_owned())
                .reads_as(text.project_name.clone())
                .flex_none()
                .max_w(px(project_room))
                .truncate()
                .text_size(px(metrics.body_size()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(InterfaceColorKey::Text))
                .child(SharedString::from(text.project_name.clone())),
        )
        .child(breadcrumb_chevron(
            metrics.small(),
            color(InterfaceColorKey::TextTertiary),
        ))
        .child(
            name.id("detail-header-name")
                .debug_selector(|| "detail-header-name".to_owned())
                .reads_as(text.worktree_name.clone())
                .flex_none()
                .max_w(px(name_room))
                .font_weight(MEDIUM_WEIGHT)
                .text_size(px(name_size))
                .with_tooltip(text.worktree_name.clone()),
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
                        .with_tooltip(branch.clone())
                }),
        )
        .children(
            fit.path
                .path_box()
                .map(|shown| path(shown).font_family(MONOSPACED_FAMILY)),
        )
        .into_any_element()
}

/// The worktree the header names and its buttons act on, mid-stage or not;
/// none while something covers the detail area, header and all.
pub(super) fn worktree_in_header(cx: &App) -> Option<&Worktree> {
    if is_detail_covered(cx) {
        return None;
    }
    saved_workspace(cx)?.selected_worktree()
}

fn header_text(worktree: &Worktree, cx: &App) -> Option<HeaderText> {
    let workspace = saved_workspace(cx)?;
    let project = workspace.project(&worktree.project_id)?;
    let is_renamed = workspace.custom_name_of(worktree.id()).is_some();
    let home = home_directory();
    let settings = shared_settings::project_in_force(project, cx).settings;
    Some(HeaderText {
        project_name: project.name(),
        worktree_name: workspace.display_name_of(worktree),
        branch_beside_custom_name: is_renamed.then(|| worktree.name()),
        path: abbreviated_path(worktree.folder(), local_home_for(project, home.as_deref())),
        is_project_unavailable: projects::is_unavailable(project.id(), cx),
        icon_glyph: picker_glyph(settings.icon_glyph.as_deref()),
        icon_tint: settings.icon_tint(),
    })
}

impl Workspace {
    /// The selected worktree's, or a clear band where the title bar sits.
    pub(super) fn kept_header(
        &mut self,
        width: f32,
        shows_panel: bool,
        window: &Window,
        cx: &mut Context<Workspace>,
    ) -> AnyElement {
        let content = worktree_in_header(cx)
            .and_then(|worktree| Some((worktree.id().clone(), header_text(worktree, cx)?)))
            .map(|(worktree, text)| HeaderContent {
                text,
                width,
                shows_toggle: !shows_panel && worktree_in_view(cx).is_some(),
                is_action_running: is_any_action_running(&worktree, self.panes.read(cx), cx),
                worktree,
            });
        let is_at_rest = self.header_menu.is_none() && self.play_menu.is_none();
        self.header.band(
            px(HEADER_HEIGHT),
            content,
            is_at_rest,
            |workspace, content, window, cx| match content {
                Some(content) => workspace.header(content, window, cx),
                None => Empty.into_any_element(),
            },
            window,
            cx,
        )
    }

    fn header(
        &self,
        content: &HeaderContent,
        window: &Window,
        cx: &Context<Workspace>,
    ) -> AnyElement {
        let appearance = cx.global::<Appearance>();
        let width_of = line_width_in(window, appearance.ui_font_family.clone());
        let text = worktree_header(
            &content.text,
            content.width - header_buttons_width(content.shows_toggle),
            appearance.theme,
            appearance.metrics,
            &width_of,
        );
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .bg(appearance
                .theme
                .interface_color(InterfaceColorKey::Background, InterfaceSection::Header))
            .child(div().flex_1().min_w_0().child(text))
            .child(self.header_buttons(content, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext, Window};
    use multishell_ui::fonts::platform_ui_font_family;
    use multishell_ui::picker_glyphs::picker_glyph;
    use multishell_ui::text_width::line_width_in;
    use multishell_ui::theme::default_theme;

    use super::*;

    fn widths(branch: Option<f32>) -> HeaderWidths {
        HeaderWidths {
            kept: 300.0,
            branch,
            path: 200.0,
        }
    }

    struct NarrowHeader {
        project: &'static str,
        ui_font_size: f32,
    }

    const NARROWEST: f32 = 154.0;

    impl Render for NarrowHeader {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let text = HeaderText {
                project_name: self.project.to_owned(),
                worktree_name: "sidebar-rework".to_owned(),
                branch_beside_custom_name: None,
                path: "~/code/widgets".to_owned(),
                is_project_unavailable: false,
                icon_glyph: picker_glyph(None),
                icon_tint: None,
            };
            let width_of = line_width_in(window, platform_ui_font_family(cx));
            let metrics = Metrics::new(self.ui_font_size);
            let header = worktree_header(&text, NARROWEST, default_theme(), metrics, &width_of);
            div().w(px(NARROWEST)).child(header)
        }
    }

    #[test]
    fn the_project_and_the_worktree_both_keep_part_of_their_names_in_the_narrowest_header() {
        for (project, ui_font_size) in [("multishell", 13.0), ("payments-service", 18.0)] {
            let mut cx = TestAppContext::single();
            let (_, cx) = cx.add_window_view(|_, _| NarrowHeader {
                project,
                ui_font_size,
            });
            cx.run_until_parked();
            let project = cx.debug_bounds("detail-header-project").unwrap();
            let name = cx.debug_bounds("detail-header-name").unwrap();

            assert!(project.size.width > px(25.0), "{project:?}");
            assert!(name.size.width > px(25.0), "{name:?}");
            assert!(project.right() < name.left() && name.right() <= px(NARROWEST));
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
}
