//! Where a dragged project lands: the block under the pointer, and the half
//! of it the pointer is in.

use multishell_core::model::project::ProjectId;
use multishell_core::shared::layout::ProjectPlacement;

use crate::components::row_insertion::is_in_lower_half;

/// What a project drag carries: the project picked up.
#[derive(Clone, Debug)]
pub(crate) struct DraggedProject(pub(crate) ProjectId);

/// The block a dragged project is over, and the side its line is drawn on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProjectInsertion {
    pub(crate) project: ProjectId,
    pub(crate) placement: ProjectPlacement,
}

impl ProjectInsertion {
    /// The side of `id`'s block the line goes, `None` for none: an insertion
    /// outlives a drag let go outside the list.
    pub(crate) fn placement_on(
        &self,
        id: &ProjectId,
        is_dragging: bool,
    ) -> Option<ProjectPlacement> {
        (is_dragging && self.project == *id).then_some(self.placement)
    }
}

/// The upper half above, the lower half below.
pub(crate) fn drop_placement(position: f32, length: f32) -> ProjectPlacement {
    if is_in_lower_half(position, length) {
        ProjectPlacement::Below
    } else {
        ProjectPlacement::Above
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn target() -> ProjectInsertion {
        ProjectInsertion {
            project: PathBuf::from("/repos/demo"),
            placement: ProjectPlacement::Below,
        }
    }

    #[test]
    fn the_line_is_drawn_on_the_block_under_the_pointer_on_the_side_it_is_on() {
        assert_eq!(
            target().placement_on(&PathBuf::from("/repos/demo"), true),
            Some(ProjectPlacement::Below)
        );
    }

    #[test]
    fn another_block_draws_no_line() {
        assert_eq!(
            target().placement_on(&PathBuf::from("/repos/other"), true),
            None
        );
    }

    #[test]
    fn an_insertion_left_over_from_an_ended_drag_draws_no_line() {
        assert_eq!(
            target().placement_on(&PathBuf::from("/repos/demo"), false),
            None
        );
    }

    #[test]
    fn the_lower_half_places_a_project_below_and_the_upper_above() {
        assert_eq!(drop_placement(50.0, 100.0), ProjectPlacement::Below);
        assert_eq!(drop_placement(10.0, 100.0), ProjectPlacement::Above);
    }
}
