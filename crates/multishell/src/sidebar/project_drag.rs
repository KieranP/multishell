//! Where a dragged project lands: the block under the pointer, and the half
//! of it the pointer is in.

use multishell_core::model::project::ProjectId;
use multishell_core::shared::layout::ProjectPlacement;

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

/// The upper half above, the lower half from its midpoint on below; a block
/// not yet measured reads as its upper half.
pub(crate) fn drop_placement(position: f32, length: f32) -> ProjectPlacement {
    if length > 0.0 && position >= length / 2.0 {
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
    fn the_pointer_before_the_midpoint_is_in_the_upper_half() {
        assert_eq!(drop_placement(0.0, 100.0), ProjectPlacement::Above);
        assert_eq!(drop_placement(49.9, 100.0), ProjectPlacement::Above);
    }

    #[test]
    fn the_midpoint_itself_is_the_lower_half() {
        assert_eq!(drop_placement(50.0, 100.0), ProjectPlacement::Below);
        assert_eq!(drop_placement(100.0, 100.0), ProjectPlacement::Below);
    }

    #[test]
    fn a_block_not_yet_measured_reads_as_the_upper_half() {
        assert_eq!(drop_placement(30.0, 0.0), ProjectPlacement::Above);
    }
}
