//! A worktree's groups side by side, what each does as a tab is dragged over it, and the dividers
//! of groups and panes. See docs/design/tabs-and-groups/groups-and-dragging.md.

use gpui::{
    ClickEvent, Context, Div, DragMoveEvent, ElementId, IntoElement, Pixels, Point, Role, Size,
    Stateful, Window, div, prelude::*, px,
};
use multishell_core::shared::layout::{SplitAxis, TabPlacement, split_sizes};
use multishell_ui::appearance::Appearance;
use multishell_ui::components::empty_drag_preview::EmptyDragPreview;
use multishell_ui::components::split_divider::split_divider;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection};

use super::drawn_group::{DrawnGroup, StripTab};
use super::drop_bands::band;
use super::pane_tree_view::PaneLook;
use super::split_drag::{DraggedDivider, SplitDrag, SplitIdentity, save_split_weights};
use super::split_math::{can_halve, evened, split_room};
use super::tab_area::{TabArea, focus_group};
use super::tab_drag::{Band, DraggedTab, band_at};
use super::tab_drops::TabDrop;
use crate::spoken::tab_group;
use crate::words::t;

impl TabArea {
    pub(super) fn groups_row(
        &mut self,
        groups: &[DrawnGroup],
        window: &Window,
        cx: &mut Context<TabArea>,
    ) -> impl IntoElement + use<> {
        let identity = SplitIdentity::of_groups(groups.iter().map(|group| group.id));
        let saved: Vec<f64> = groups.iter().map(|group| group.weight).collect();
        let weights = self.weights_shown(&identity, &saved);
        let room = split_room(f64::from(self.width()), groups.len());
        let widths = split_sizes(&weights, room);
        let look = self.pane_look(groups, cx);
        let mut row = div()
            .flex()
            .flex_row()
            .size_full()
            .on_drag_move(self.divider_mover(identity.clone(), saved.clone(), cx));
        for (index, (group, width)) in groups.iter().zip(widths).enumerate() {
            if index > 0 {
                let id = ElementId::NamedInteger("group-divider".into(), index as u64);
                let divider = self
                    .divider(id, &identity, index - 1, &saved, look, cx)
                    .debug_selector(move || format!("group-divider {index}"));
                row = row.child(divider);
            }
            let width = width as f32;
            let spoken_position = tab_group(index + 1, groups.len(), group.is_focused);
            row = row.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(px(width))
                    .h_full()
                    .child(self.kept_strip(group, spoken_position, width, window, cx))
                    .child(self.group_body(group, width, look, cx)),
            );
        }
        row
    }

    /// A divider drag's weights while it holds this split, else the saved ones.
    pub(super) fn weights_shown(&self, identity: &SplitIdentity, saved: &[f64]) -> Vec<f64> {
        self.split_drag
            .as_ref()
            .and_then(|drag| drag.shown_weights(identity, saved))
            .map_or_else(|| saved.to_vec(), <[f64]>::to_vec)
    }

    /// The divider after `index` in its split: dragged to resize the two sides of it,
    /// double clicked to even out the whole split.
    pub(super) fn divider(
        &self,
        id: ElementId,
        identity: &SplitIdentity,
        index: usize,
        saved: &[f64],
        look: PaneLook,
        cx: &mut Context<TabArea>,
    ) -> Stateful<Div> {
        let dragged = DraggedDivider {
            identity: identity.clone(),
            index,
        };
        let (owner, even) = (identity.owner.clone(), evened(saved));
        split_divider(id, identity.axis, look.divider)
            .on_drag(dragged, |_, _, _, cx| cx.new(|_| EmptyDragPreview))
            .on_click(cx.listener(move |area, event: &ClickEvent, _, cx| {
                if event.click_count() == 2
                    && let Some(even) = &even
                {
                    save_split_weights(&owner, even, &area.worktree, cx);
                }
            }))
    }

    /// What a split's container does as one of its own dividers is dragged.
    pub(super) fn divider_mover(
        &self,
        identity: SplitIdentity,
        saved: Vec<f64>,
        cx: &mut Context<TabArea>,
    ) -> impl Fn(&DragMoveEvent<DraggedDivider>, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |area, event: &DragMoveEvent<DraggedDivider>, _, cx| {
            let dragged = event.drag(cx);
            if dragged.identity != identity {
                return;
            }
            let index = dragged.index;
            let moved = event.event.position - area.pressed_at;
            let (translation, length) = along(identity.axis, moved, event.bounds.size);
            let holds_this = area
                .split_drag
                .as_ref()
                .is_some_and(|drag| *drag.identity() == identity);
            if !holds_this {
                area.split_drag = Some(SplitDrag::begin(identity.clone(), &saved));
            }
            if let Some(drag) = area.split_drag.as_mut() {
                drag.moved(index, translation, length, &saved);
                cx.notify();
            }
        })
    }

    fn group_body(
        &mut self,
        group: &DrawnGroup,
        width: f32,
        look: PaneLook,
        cx: &mut Context<TabArea>,
    ) -> impl IntoElement + use<> {
        let id = group.id;
        let content = group.shown_tab().and_then(|tab| match tab {
            StripTab::Terminal(tab) => {
                Some(self.pane_node(&tab.root, tab.id, Vec::new(), look, cx))
            }
            StripTab::File { id, .. } | StripTab::AllChanges { id } => {
                let view = self.file_view(*id)?.clone();
                view.set_width(width, cx);
                Some(view.into_element())
            }
        });
        let holds_panes = group.shown_terminal_tab().is_some();
        let shows_bands = self
            .tab_drag
            .as_ref()
            .is_some_and(|drag| drag.shows_bands(id))
            && can_halve(f64::from(width));
        let lit = self.tab_drag.as_ref().and_then(|drag| drag.band);
        let theme = cx.global::<Appearance>().theme;
        let selection =
            theme.interface_color(InterfaceColorKey::Selection, InterfaceSection::TerminalTab);
        div()
            .id(ElementId::Uuid(id.uuid()))
            .relative()
            .flex_1()
            .min_h_0()
            .bg(look.background)
            .children(content)
            .debug_selector(move || format!("group-body {id}"))
            .when(self.tab_drag.is_some(), |body| {
                body.role(Role::Group)
                    .aria_label(t!("tab-move-to-this-group"))
            })
            // A pane takes the focus itself; in the capture phase, as a file's
            // text keeps the click that selects in it.
            .when(!holds_panes, |body| {
                body.capture_any_mouse_down(cx.listener(move |_, _, _, cx| {
                    focus_group(id, cx);
                }))
            })
            // Over what the group shows, as a file's page hides what is behind it from the pointer.
            .when(self.tab_drag.is_some(), |body| {
                body.child(div().absolute().inset_0().on_drop(cx.listener(
                    move |area, _: &DraggedTab, window, cx| {
                        let band = area
                            .tab_drag
                            .as_ref()
                            .and_then(|drag| drag.band)
                            .filter(|band| band.group == id);
                        let drop = band.map_or(TabDrop::Area(id), TabDrop::Band);
                        area.drop_tab(drop, window, cx);
                    },
                )))
            })
            .when(shows_bands, |body| {
                body.child(band(TabPlacement::Before, lit, id, selection))
                    .child(band(TabPlacement::After, lit, id, selection))
            })
            .on_drag_move(
                cx.listener(move |area, event: &DragMoveEvent<DraggedTab>, _, cx| {
                    let Some(drag) = area.tab_drag.as_mut() else {
                        return;
                    };
                    let position = event.event.position;
                    let before = (drag.hovered_group, drag.band);
                    if event.bounds.contains(&position) {
                        drag.hovered_group = Some(id);
                        let x = f32::from(position.x - event.bounds.left());
                        let halves = can_halve(f64::from(event.bounds.size.width));
                        drag.band = band_at(x, f32::from(event.bounds.size.width))
                            .filter(|_| halves)
                            .map(|placement| Band {
                                group: id,
                                placement,
                            });
                    } else if drag.hovered_group == Some(id) {
                        drag.hovered_group = None;
                        drag.band = None;
                    }
                    if before != (drag.hovered_group, drag.band) {
                        cx.notify();
                    }
                }),
            )
    }
}

/// How far the pointer moved along a split's axis, and the split's length.
fn along(axis: SplitAxis, moved: Point<Pixels>, size: Size<Pixels>) -> (f64, f64) {
    match axis {
        SplitAxis::Horizontal => (f64::from(moved.x), f64::from(size.width)),
        SplitAxis::Vertical => (f64::from(moved.y), f64::from(size.height)),
    }
}
