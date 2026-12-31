//! What a tab drag does to its area: the shuffle in the tab's strip, the mark on another's, the
//! drop and the way back. See docs/design/tabs-and-groups/groups-and-dragging.md.

use gpui::{App, Context, DragMoveEvent, ScrollHandle, Window};
use multishell_core::model::tabs::{GroupId, TabId};
use multishell_core::model::workspace::SavedWorkspace;
use multishell_core::shared::layout::TabPlacement;

use super::split_drag::save_split_weights;
use super::strip_layout::StripFit;
use super::strip_scroll::travelled;
use super::tab_area::TabArea;
use super::tab_drag::{Band, DraggedTab, Insertion, TabDragState, TabHome, shuffled_order};
use crate::workspace_state::{change_if_changed, saved_workspace};

/// Where a dragged tab is let go inside an area.
#[derive(Clone, Copy, Debug)]
pub(super) enum TabDrop {
    /// The shuffle has already put it where it was let go.
    OwnStrip,
    Tab(TabId, TabPlacement),
    /// Another group's strip clear of its tabs.
    Strip(GroupId),
    /// A group's body away from its bands.
    Area(GroupId),
    Band(Band),
}

impl TabArea {
    /// Over its own strip the dragged tab moves as the pointer passes each
    /// neighbour; over another, the strip marks where it would land.
    pub(super) fn drag_moved(
        &mut self,
        event: &DragMoveEvent<DraggedTab>,
        strip: &[TabId],
        scroll: &ScrollHandle,
        fit: StripFit,
        cx: &mut Context<TabArea>,
    ) {
        let DraggedTab(dragged) = *event.drag(cx);
        if self.tab_drag.is_none() {
            return;
        }
        let position = event.event.position;
        let target = event
            .bounds
            .contains(&position)
            .then(|| {
                let x = f32::from(position.x - event.bounds.left()) + travelled(scroll, fit);
                fit.layout.drop_target(x, fit.count)
            })
            .flatten()
            .and_then(|(index, placement)| Some((*strip.get(index)?, placement)));
        let Some((anchor, placement)) = target else {
            if let Some(drag) = self.tab_drag.as_mut()
                && drag.insertion.is_some_and(|it| strip.contains(&it.tab))
            {
                drag.insertion = None;
                cx.notify();
            }
            return;
        };
        if strip.contains(&dragged)
            && let Some((before, after)) = self.shuffle(dragged, placement, anchor, cx)
            && !cx.reduce_motion()
        {
            let now = cx.background_executor().now();
            let tab_width = fit.layout.tab_width;
            self.slides.shuffled(&before, &after, |_| tab_width, now);
        }
        let insertion = Some(Insertion {
            tab: anchor,
            placement,
        });
        if let Some(drag) = self.tab_drag.as_mut()
            && drag.insertion != insertion
        {
            drag.insertion = insertion;
            cx.notify();
        }
    }

    /// The tab passing over `anchor` in its own strip moves there at once, so the
    /// strip shows where it would land; its order before and after, where it moved.
    fn shuffle(
        &mut self,
        id: TabId,
        placement: TabPlacement,
        anchor: TabId,
        cx: &mut App,
    ) -> Option<(Vec<TabId>, Vec<TabId>)> {
        let before = strip_holding(saved_workspace(cx)?, id);
        let after = shuffled_order(&before, id, placement, anchor)?;
        change_if_changed(cx, |store| store.move_tab(id, placement, anchor))
            .then_some((before, after))
    }

    pub(crate) fn is_dragging_a_tab(&self, cx: &App) -> bool {
        self.tab_drag.is_some() && cx.has_active_drag()
    }

    /// A drag starting on one of this area's tabs.
    pub(super) fn begin_tab_drag(&mut self, id: TabId, strip: &[TabId]) {
        if self.tab_drag.as_ref().is_none_or(|drag| drag.tab != id) {
            self.tab_drag = Some(TabDragState::begin(id, TabHome::in_strip(strip, id)));
        }
    }

    /// A release the area takes. A move refused puts the tab back where its
    /// drag began; its own strip keeps it where the shuffle left it.
    pub(super) fn drop_tab(
        &mut self,
        drop: TabDrop,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        let Some(TabDragState { tab: id, home, .. }) = self.tab_drag.take() else {
            return;
        };
        cx.notify();
        cx.defer_in(window, move |area, window, cx| {
            let stays = matches!(drop, TabDrop::OwnStrip)
                && saved_workspace(cx).is_some_and(|workspace| workspace.tab_ref(id).is_some());
            let moved = change_if_changed(cx, |store| match drop {
                TabDrop::OwnStrip => false,
                TabDrop::Tab(anchor, placement) => store.move_tab(id, placement, anchor),
                TabDrop::Strip(group) | TabDrop::Area(group) => store.move_tab_to_end_of(id, group),
                TabDrop::Band(band) => store
                    .move_tab_to_new_group(id, band.placement, band.group)
                    .is_some(),
            });
            if stays || moved {
                area.take_keyboard(window, cx);
            } else {
                area.slides.stop();
                put_back(id, &home, cx);
            }
        });
    }

    /// Drags that ended where nothing took them: a tab goes back, and a
    /// divider keeps where it was let go.
    pub(super) fn settle_drags(&mut self, cx: &mut Context<TabArea>) {
        if cx.has_active_drag() {
            return;
        }
        if let Some(TabDragState { tab: id, home, .. }) = self.tab_drag.take() {
            self.slides.stop();
            cx.defer(move |cx| put_back(id, &home, cx));
        }
        if let Some(drag) = self.split_drag.take() {
            let worktree = self.worktree.clone();
            cx.defer(move |cx| {
                let Some((owner, weights)) =
                    saved_workspace(cx).and_then(|it| drag.ended_in(it, &worktree))
                else {
                    return;
                };
                save_split_weights(&owner, &weights, &worktree, cx);
            });
        }
    }
}

/// Back between the neighbours it had as its drag began.
fn put_back(id: TabId, home: &TabHome, cx: &mut App) {
    change_if_changed(cx, |store| {
        let strip = strip_holding(store.workspace(), id);
        let way_back = home.way_back(&strip).filter(|(placement, anchor)| {
            shuffled_order(&strip, id, *placement, *anchor).is_some()
        });
        way_back.is_some_and(|(placement, anchor)| store.move_tab(id, placement, anchor))
    });
}

/// The tab's own group's, in order; empty once the tab has gone.
fn strip_holding(workspace: &SavedWorkspace, id: TabId) -> Vec<TabId> {
    let tab = workspace.tab_ref(id);
    tab.map(|tab| workspace.tab_ids_in_group(tab.group_id()))
        .unwrap_or_default()
}
