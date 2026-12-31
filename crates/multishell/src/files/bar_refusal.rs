//! The refusals a file tab and the All changes tab share.

/// Why a step or find asked from the command line is refused: no rows to act
/// on, or the arrow that way is greyed out or would undo the last step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BarRefusal {
    GitNotFound,
    NotRead,
    ShowsImage,
    ShowsNotice,
    ShowsRenderedPage,
    NoChangeThatWay,
    NotYetTaken,
}
