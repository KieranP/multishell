//! What a dragged project looks like, and where it lands: the block under the
//! pointer, and the half of it the pointer is in.

use gpui::{Context, DragMoveEvent, Render, Window, prelude::*};
use multishell_core::model::project::ProjectId;
use multishell_core::shared::layout::ProjectPlacement;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::row_insertion::is_in_lower_half;

use super::Sidebar;
use super::project_row::ProjectRowPicture;
use crate::projects;

/// What a project drag carries: the project picked up.
#[derive(Clone, Debug)]
pub(super) struct DraggedProject(pub(super) ProjectId);

/// The row picked up, following the pointer by the point it was taken at.
pub(super) struct DraggedProjectPreview(pub(super) ProjectRowPicture);

impl Render for DraggedProjectPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = cx.global::<Appearance>();
        self.0
            .drawn(appearance.theme, appearance.metrics)
            .font_family(appearance.ui_font_family.clone())
            .debug_selector(|| "dragged-project-row".to_owned())
    }
}

/// The block a dragged project is over, and the side its line is drawn on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ProjectInsertion {
    project: ProjectId,
    placement: ProjectPlacement,
}

impl ProjectInsertion {
    /// The side of `id`'s block the line goes, `None` for none: an insertion
    /// outlives a drag let go outside the list.
    pub(super) fn placement_on(
        &self,
        id: &ProjectId,
        is_dragging: bool,
    ) -> Option<ProjectPlacement> {
        (is_dragging && self.project == *id).then_some(self.placement)
    }
}

/// The upper half above, the lower half below.
fn drop_placement(position: f32, length: f32) -> ProjectPlacement {
    if is_in_lower_half(position, length) {
        ProjectPlacement::Below
    } else {
        ProjectPlacement::Above
    }
}

impl Sidebar {
    pub(super) fn track_drag(
        &mut self,
        project: &ProjectId,
        event: &DragMoveEvent<DraggedProject>,
        cx: &mut Context<Sidebar>,
    ) {
        let (bounds, position) = (event.bounds, event.event.position);
        // A block runs on behind the footer where the list is scrolled.
        let is_over = bounds.contains(&position) && self.list_scroll.bounds().contains(&position);
        if !is_over {
            let insertion = self.insertion.as_ref();
            if insertion.is_some_and(|it| it.project == *project) {
                self.insertion = None;
                cx.notify();
            }
            return;
        }
        let next = ProjectInsertion {
            project: project.clone(),
            placement: drop_placement(
                f32::from(position.y - bounds.top()),
                f32::from(bounds.size.height),
            ),
        };
        if self.insertion.as_ref() != Some(&next) {
            self.insertion = Some(next);
            cx.notify();
        }
    }

    pub(crate) fn is_dragging_a_project(&self) -> bool {
        self.drag_preview.upgrade().is_some()
    }

    pub(super) fn drop_project(
        &mut self,
        moving: &ProjectId,
        anchor: &ProjectId,
        cx: &mut Context<Sidebar>,
    ) {
        let insertion = self.insertion.take();
        if let Some(insertion) = insertion.filter(|insertion| insertion.project == *anchor) {
            projects::move_project(moving, insertion.placement, anchor, cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> ProjectInsertion {
        ProjectInsertion {
            project: ProjectId::new("/repos/demo"),
            placement: ProjectPlacement::Below,
        }
    }

    #[test]
    fn the_line_is_drawn_on_the_block_under_the_pointer_on_the_side_it_is_on() {
        assert_eq!(
            target().placement_on(&ProjectId::new("/repos/demo"), true),
            Some(ProjectPlacement::Below)
        );
    }

    #[test]
    fn another_block_draws_no_line() {
        assert_eq!(
            target().placement_on(&ProjectId::new("/repos/other"), true),
            None
        );
    }

    #[test]
    fn an_insertion_left_over_from_an_ended_drag_draws_no_line() {
        assert_eq!(
            target().placement_on(&ProjectId::new("/repos/demo"), false),
            None
        );
    }

    #[test]
    fn the_lower_half_places_a_project_below_and_the_upper_above() {
        assert_eq!(drop_placement(50.0, 100.0), ProjectPlacement::Below);
        assert_eq!(drop_placement(10.0, 100.0), ProjectPlacement::Above);
    }
}
