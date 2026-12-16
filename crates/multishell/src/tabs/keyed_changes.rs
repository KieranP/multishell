//! What only a Ghostty keybind asks of the tab in front, with no menu item for
//! it. See Docs/design/terminals/keybinds.md.

use gpui::{Context, Window};
use multishell_core::model::tabs::PaneDirection;
use multishell_core::shared::layout::{TabPlacement, equal_weights};

use super::split_math::{MINIMUM_PANE_LENGTH, drawn_length, transferring};
use super::tab_area::TabArea;
use crate::workspace_state::{change, change_if_changed, saved_workspace};

impl TabArea {
    /// Round the ends of its own strip, as Ghostty moves one.
    pub(crate) fn move_tab_in_front(&mut self, places: isize, cx: &mut Context<TabArea>) {
        let moved = saved_workspace(cx).and_then(|workspace| {
            let tab = self.tab_in_front(cx)?;
            let strip = workspace.tabs_in_group(tab.group_id());
            let from = strip.iter().position(|it| it.id() == tab.id())?;
            let count = isize::try_from(strip.len()).ok()?;
            let step = places.rem_euclid(count);
            let to = usize::try_from((isize::try_from(from).ok()? + step) % count).ok()?;
            let placement = if to > from {
                TabPlacement::After
            } else {
                TabPlacement::Before
            };
            (to != from).then(|| (tab.id(), placement, strip[to].id()))
        });
        if let Some((tab, placement, anchor)) = moved {
            change_if_changed(cx, |store| store.move_tab(tab, placement, anchor));
        }
    }

    pub(crate) fn focus_pane_beside(
        &mut self,
        direction: PaneDirection,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        let beside = self
            .active_tab(cx)
            .and_then(|tab| tab.root.pane_beside(tab.focused_session_id, direction));
        if let Some(beside) = beside {
            change_if_changed(cx, |store| store.focus_session(beside));
        }
        self.take_keyboard(window, cx);
    }

    /// Moves the divider by the focused pane as a drag of it would.
    pub(crate) fn resize_focused_pane(
        &mut self,
        direction: PaneDirection,
        points: u16,
        cx: &mut Context<TabArea>,
    ) {
        let Some(tab) = self.active_tab(cx) else {
            return;
        };
        let resized = tab
            .root
            .divider_by(tab.focused_session_id, direction.axis())
            .and_then(|divider| {
                let (axis, sides) = tab.root.split_at(&divider.path)?;
                let weights = tab.root.weights_at(&divider.path)?;
                let panes = self.panes.read(cx);
                let length =
                    drawn_length(sides, axis, |id| panes.pane(id)?.read(cx).drawn_bounds())?;
                let distance = f64::from(points);
                let moved = transferring(
                    if direction.is_forward() {
                        distance
                    } else {
                        -distance
                    },
                    divider.index,
                    &weights,
                    length,
                    MINIMUM_PANE_LENGTH,
                );
                (moved != weights).then_some((divider.path, moved))
            });
        if let Some((path, weights)) = resized {
            change(cx, |store| store.set_split_weights(&weights, &path, tab.id));
        }
    }

    pub(crate) fn equalize_panes(&mut self, cx: &mut Context<TabArea>) {
        if let Some(tab) = self.active_tab(cx) {
            change(cx, |store| {
                for (path, sides) in tab.root.splits() {
                    store.set_split_weights(&equal_weights(sides), &path, tab.id);
                }
            });
        }
    }

    pub(crate) fn title_tab_in_front(
        &mut self,
        title: &str,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        if let Some(tab) = self.active_tab(cx) {
            self.rename_from_outside(tab.id, Some(title), window, cx);
        }
    }

    pub(crate) fn begin_renaming_tab_in_front(
        &mut self,
        window: &mut Window,
        cx: &mut Context<TabArea>,
    ) {
        if let Some(tab) = self.active_tab(cx) {
            self.begin_renaming(&tab, true, window, cx);
        }
    }
}
