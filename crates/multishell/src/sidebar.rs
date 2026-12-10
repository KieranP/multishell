//! The project column: the band under the traffic lights with New Project,
//! the Projects header, a row per project, and the counts at its foot.

mod project_drag;
mod project_row;
mod sidebar_width;

use gpui::{
    AnyElement, Context, DragMoveEvent, FontWeight, Hsla, IntoElement, MouseButton, MouseDownEvent,
    PathPromptOptions, Pixels, Point, PromptLevel, Render, SharedString, Window, div, prelude::*,
    px, svg,
};
use multishell_core::model::project::{Project, ProjectId};
use multishell_core::shared::layout::ProjectPlacement;

use crate::app::log_error;
use crate::appearance::Appearance;
use crate::components::context_menu::{ContextMenuColors, ContextMenuItem, context_menu};
use crate::icons::Icon;
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, HAIRLINE_THICKNESS, HEADER_GLYPH_BUTTON_GAP,
    HEADER_GLYPH_BUTTON_SIDE, HEADER_GLYPH_SIDE, HEADER_HEIGHT, Metrics, PANEL_FOOTER_HEIGHT,
    PANEL_SIDE_INSET, SECTION_HEADER_HEIGHT, SIDEBAR_LIST_SIDE_INSET, SIDEBAR_LIST_TOP_GAP,
    SIDEBAR_ROW_BUTTON_WIDTH, SIDEBAR_ROW_SIDE_INSET, SIDEBAR_ROW_SPACING,
};
use crate::projects;
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace_state::saved_workspace;
use project_drag::{DraggedProject, ProjectInsertion, drop_placement};
use project_row::{project_row, project_row_look, toggle_area};

pub(crate) use sidebar_width::{INITIAL_SIDEBAR_WIDTH, dragged_sidebar_width, sidebar_width_range};

/// Below the Projects label, before the first row.
const SECTION_HEADER_BOTTOM_GAP: f32 = 2.0;
/// Under the last row, so it never sits against the footer.
const LIST_BOTTOM_GAP: f32 = 12.0;
/// The sort glyph rests dimmer than the label beside it.
const SORT_GLYPH_OPACITY: f32 = 0.7;
/// SF Symbols' arrow.up.arrow.down at the badge size is this much wider than
/// the badge size, measured on the Swift baseline.
const SORT_GLYPH_SCALE: f32 = 1.4;
const INSERTION_LINE_THICKNESS: f32 = 2.0;
const INSERTION_LINE_SIDE_INSET: f32 = 4.0;

pub(crate) struct Sidebar {
    width: f32,
    menu: Option<ProjectMenu>,
    insertion: Option<ProjectInsertion>,
}

/// A project's context menu, open where it was asked for.
struct ProjectMenu {
    project: ProjectId,
    position: Point<Pixels>,
}

/// A project row following the pointer while it is dragged.
struct DraggedProjectPreview {
    name: SharedString,
}

impl Render for DraggedProjectPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let color = |key| {
            appearance
                .theme
                .interface_color(key, InterfaceSection::ProjectsPanel)
        };
        div()
            .px(px(SIDEBAR_ROW_SIDE_INSET))
            .py(px(4.0))
            .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
            .bg(color(InterfaceColorKey::Fill))
            .font_family(appearance.ui_font_family.clone())
            .text_size(px(appearance.metrics.body_size()))
            .font_weight(FontWeight::MEDIUM)
            .text_color(color(InterfaceColorKey::Text))
            .child(self.name.clone())
    }
}

impl Sidebar {
    pub(crate) fn new() -> Sidebar {
        Sidebar {
            width: INITIAL_SIDEBAR_WIDTH,
            menu: None,
            insertion: None,
        }
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    /// The folder picker, then the repository holding the folder picked; a
    /// folder in none is said so in an alert, as Swift's New Project did.
    fn new_project(&mut self, window: &mut Window, cx: &mut Context<Sidebar>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("sidebar-new-project").into()),
        });
        cx.spawn_in(window, async move |_, cx| {
            let folder = match picked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(error)) => {
                    log_error("opening the folder picker", &error);
                    None
                }
                _ => None,
            };
            let Some(folder) = folder else { return };
            let Ok(adding) = cx.update(|_, cx| projects::add_project(folder.clone(), cx)) else {
                return;
            };
            if adding.await.is_some() {
                return;
            }
            let _closed = cx.update(|window, cx| {
                let path = folder.display().to_string();
                let message = t!("error-not-a-repository-message", path = path);
                let ok = t!("action-ok");
                drop(window.prompt(
                    PromptLevel::Critical,
                    &t!("error-not-a-repository-title"),
                    Some(&message),
                    &[ok.as_str()],
                    cx,
                ));
            });
        })
        .detach();
    }

    /// Asks first, naming what goes and what stays on disk.
    fn confirm_removal(
        &mut self,
        project: &Project,
        window: &mut Window,
        cx: &mut Context<Sidebar>,
    ) {
        let id = project.id().clone();
        let remove = t!("project-removal-remove");
        let cancel = t!("action-cancel");
        let answer = window.prompt(
            PromptLevel::Warning,
            &t!("project-removal-title", name = project.name()),
            Some(&t!("project-removal-message")),
            &[remove.as_str(), cancel.as_str()],
            cx,
        );
        cx.spawn(async move |_, cx| {
            if answer.await == Ok(0) {
                cx.update(|cx| projects::remove_project(&id, cx));
            }
        })
        .detach();
    }

    fn open_menu(&mut self, project: ProjectId, event: &MouseDownEvent, cx: &mut Context<Sidebar>) {
        self.menu = Some(ProjectMenu {
            project,
            position: event.position,
        });
        cx.notify();
    }

    fn track_drag(
        &mut self,
        project: &ProjectId,
        event: &DragMoveEvent<DraggedProject>,
        cx: &mut Context<Sidebar>,
    ) {
        let bounds = event.bounds;
        if !bounds.contains(&event.event.position) {
            return;
        }
        let next = ProjectInsertion {
            project: project.clone(),
            placement: drop_placement(
                f32::from(event.event.position.y - bounds.top()),
                f32::from(bounds.size.height),
            ),
        };
        if self.insertion.as_ref() != Some(&next) {
            self.insertion = Some(next);
            cx.notify();
        }
    }

    fn drop_project(&mut self, moving: &ProjectId, anchor: &ProjectId, cx: &mut Context<Sidebar>) {
        let insertion = self.insertion.take();
        if let Some(insertion) = insertion.filter(|insertion| insertion.project == *anchor) {
            projects::move_project(moving, insertion.placement, anchor, cx);
        }
        cx.notify();
    }

    fn header(&self, theme: &Theme, cx: &mut Context<Sidebar>) -> impl IntoElement + use<> {
        let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
        let button = |id: &'static str, icon: Icon| {
            div()
                .id(id)
                .group(id)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .size(px(HEADER_GLYPH_BUTTON_SIDE))
                .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
                .hover(|button| button.bg(color(InterfaceColorKey::Fill)))
                .child(
                    svg()
                        .path(icon.path())
                        .size(px(HEADER_GLYPH_SIDE))
                        .text_color(color(InterfaceColorKey::TextSecondary))
                        .group_hover(id, |glyph| glyph.text_color(color(InterfaceColorKey::Text))),
                )
        };
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .gap(px(HEADER_GLYPH_BUTTON_GAP))
            .h(px(HEADER_HEIGHT))
            .px(px(PANEL_SIDE_INSET))
            .child(button("filter-projects", Icon::MagnifyingGlass))
            .child(
                button("new-project", Icon::FolderPlus).on_click(
                    cx.listener(|sidebar, _, window, cx| sidebar.new_project(window, cx)),
                ),
            )
    }

    fn project_block(
        &self,
        index: usize,
        project: &Project,
        is_dragging: bool,
        theme: &Theme,
        metrics: Metrics,
        cx: &mut Context<Sidebar>,
    ) -> impl IntoElement + use<> {
        let id = project.id().clone();
        let look = project_row_look(project.is_expanded, projects::is_missing(&id, cx));
        let toggle = {
            let id = id.clone();
            let is_expanded = project.is_expanded;
            toggle_area(project.name(), look, theme, metrics)
                .id(("toggle-project", index))
                .on_click(move |_, _, cx| projects::set_expanded(&id, !is_expanded, cx))
        };
        let row = project_row(toggle, ("new-worktree", index), theme, metrics);
        let insertion = self
            .insertion
            .as_ref()
            .and_then(|insertion| insertion.placement_on(&id, is_dragging));
        let line_color = theme.interface_color(
            InterfaceColorKey::Selection,
            InterfaceSection::ProjectsPanel,
        );
        let (menu_id, move_id, drop_id) = (id.clone(), id.clone(), id);
        let name = SharedString::from(project.name());
        div()
            .id(("project-block", index))
            .relative()
            .child(row)
            .when_some(insertion, |block, placement| {
                block.child(insertion_line(placement, line_color))
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |sidebar, event: &MouseDownEvent, _, cx| {
                    sidebar.open_menu(menu_id.clone(), event, cx);
                }),
            )
            .on_drag(DraggedProject(move_id.clone()), move |_, _, _, cx| {
                let name = name.clone();
                cx.new(|_| DraggedProjectPreview { name })
            })
            .on_drag_move(cx.listener(
                move |sidebar, event: &DragMoveEvent<DraggedProject>, _, cx| {
                    sidebar.track_drag(&move_id, event, cx);
                },
            ))
            .on_drop(
                cx.listener(move |sidebar, dragged: &DraggedProject, _, cx| {
                    sidebar.drop_project(&dragged.0, &drop_id, cx);
                }),
            )
    }

    fn menu(
        &self,
        theme: &Theme,
        metrics: Metrics,
        cx: &mut Context<Sidebar>,
    ) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let project = saved_workspace(cx)?.project(&menu.project)?.clone();
        let color = |key| theme.interface_color(key, InterfaceSection::QuickSwitcher);
        let colors = ContextMenuColors {
            background: color(InterfaceColorKey::Background),
            border: color(InterfaceColorKey::Border),
            text: color(InterfaceColorKey::Text),
            highlight: color(InterfaceColorKey::SelectionBackground),
        };
        let remove = ContextMenuItem::new(
            t!("action-remove-project"),
            cx.listener(move |sidebar, _, window, cx| {
                sidebar.menu = None;
                sidebar.confirm_removal(&project, window, cx);
                cx.notify();
            }),
        );
        let dismiss = cx.listener(|sidebar, _: &(), _, cx| {
            sidebar.menu = None;
            cx.notify();
        });
        Some(context_menu(
            menu.position,
            vec![remove],
            colors,
            metrics.body_size(),
            move |window, cx| dismiss(&(), window, cx),
        ))
    }
}

/// On the side of the block the dragged project would land.
fn insertion_line(placement: ProjectPlacement, color: Hsla) -> impl IntoElement {
    let line = div()
        .absolute()
        .left(px(INSERTION_LINE_SIDE_INSET))
        .right(px(INSERTION_LINE_SIDE_INSET))
        .h(px(INSERTION_LINE_THICKNESS))
        .rounded_full()
        .bg(color);
    let shift = px(-INSERTION_LINE_THICKNESS / 2.0);
    match placement {
        ProjectPlacement::Above => line.top(shift),
        ProjectPlacement::Below => line.bottom(shift),
    }
}

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
        let is_dragging = cx.has_active_drag();
        let listed: Vec<Project> = saved_workspace(cx)
            .map(|workspace| workspace.projects.clone())
            .unwrap_or_default();
        let (worktrees, terminals) = saved_workspace(cx).map_or((0, 0), |workspace| {
            (workspace.worktrees.len(), workspace.sessions.len())
        });
        let blocks: Vec<_> = listed
            .iter()
            .enumerate()
            .map(|(index, project)| {
                self.project_block(index, project, is_dragging, theme, metrics, cx)
            })
            .collect();
        let empty_message = listed.is_empty().then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(metrics.secondary()))
                .text_color(color(InterfaceColorKey::TextTertiary))
                .child(SharedString::from(t!("sidebar-no-projects")))
        });
        let list = div()
            .id("project-list")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(SIDEBAR_LIST_TOP_GAP))
            .pb(px(LIST_BOTTOM_GAP))
            .px(px(SIDEBAR_LIST_SIDE_INSET))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(SIDEBAR_ROW_SPACING))
                    .child(projects_section_header(theme, metrics))
                    .children(blocks),
            )
            .children(empty_message);
        let counts = t!(
            "sidebar-counts",
            worktrees = worktrees,
            terminals = terminals
        );
        let footer = div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(PANEL_FOOTER_HEIGHT))
            .px(px(PANEL_SIDE_INSET))
            .border_t(px(HAIRLINE_THICKNESS))
            .border_color(color(InterfaceColorKey::Border))
            .text_size(px(metrics.caption()))
            .text_color(color(InterfaceColorKey::TextTertiary))
            .child(SharedString::from(counts));
        let menu = self.menu(theme, metrics, cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(self.width))
            .h_full()
            .bg(color(InterfaceColorKey::Background))
            .child(self.header(theme, cx))
            .child(list)
            .child(footer)
            .children(menu)
    }
}

/// The Projects label, with the sort glyph in the + column; the glyph's menu
/// orders worktrees, which come with step 6.
fn projects_section_header(theme: &Theme, metrics: Metrics) -> impl IntoElement + use<> {
    let color = |key| theme.interface_color(key, InterfaceSection::ProjectsPanel);
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .h(px(SECTION_HEADER_HEIGHT))
        .mb(px(SECTION_HEADER_BOTTOM_GAP))
        .px(px(SIDEBAR_ROW_SIDE_INSET))
        .child(
            div()
                .text_size(px(metrics.caption()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(InterfaceColorKey::TextTertiary))
                .child(SharedString::from(t!("sidebar-projects"))),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .w(px(SIDEBAR_ROW_BUTTON_WIDTH))
                .h_full()
                .child(
                    svg()
                        .path(Icon::Sort.path())
                        .size(px(metrics.badge() * SORT_GLYPH_SCALE))
                        .text_color(
                            color(InterfaceColorKey::TextTertiary).opacity(SORT_GLYPH_OPACITY),
                        ),
                ),
        )
}
