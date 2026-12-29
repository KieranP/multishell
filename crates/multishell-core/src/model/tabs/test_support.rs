use crate::shared::id::PaneId;

pub(super) fn pane_ids<const COUNT: usize>() -> [PaneId; COUNT] {
    [(); COUNT].map(|()| PaneId::new())
}
