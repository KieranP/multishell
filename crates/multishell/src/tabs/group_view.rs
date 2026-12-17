//! A worktree's groups side by side, their dividers, and the bands a dragged tab makes a group on.
//! See Docs/design/tabs-and-groups/groups-and-dragging.md.

use std::time::Instant;

use gpui::{
    AnyElement, ClickEvent, Context, Div, DragMoveEvent, ElementId, Hsla, IntoElement, Pixels,
    Point, Role, Size, Stateful, div, prelude::*, px, svg,
};
use multishell_core::model::tabs::{GroupId, PaneNode, TabId};
use multishell_core::shared::id::SessionId;
use multishell_core::shared::layout::{SplitAxis, TabPlacement, aligned_weights};

use super::navigation::shows_focus_ring;
use super::split_drag::{DraggedDivider, SplitDrag, SplitIdentity, save_split_weights};
use super::split_math::{
    MINIMUM_PANE_LENGTH, SPLIT_DIVIDER_THICKNESS, SPLIT_LINE_THICKNESS, available, can_halve,
    evened, sizes,
};
use super::tab_area::{GroupView, StripTab, TabArea, TabDrop, active_pane};
use super::tab_drag::{
    BAND_EDGE_OPACITY, BAND_GLYPH_OPACITY, BAND_GLYPH_SIZE, BAND_OPACITY, Band, DROP_BAND_WIDTH,
    DraggedTab, LIT_BAND_EDGE_OPACITY, LIT_BAND_OPACITY, band_at,
};
use crate::appearance::Appearance;
use crate::components::empty_drag_preview::EmptyDragPreview;
use crate::components::split_divider::{SplitDividerLook, split_divider};
use crate::icons::Icon;
use crate::spoken::{new_tab_group_band, tab_group};
use crate::terminal::FocusMarks;
use crate::text_width::TextWidth;
use crate::theme::{InterfaceColorKey, InterfaceSection, TerminalColorKey};
use crate::words::t;
use crate::workspace_state::saved_workspace;

/// How a pane tree marks the pane the keyboard is in.
#[derive(Clone, Copy)]
struct PaneLook {
    active: Option<SessionId>,
    shows_ring: bool,
    ring: Option<Hsla>,
    inactive_opacity: f32,
    background: Hsla,
    divider: SplitDividerLook,
}

impl TabArea {
    pub(super) fn groups_row(
        &mut self,
        groups: &[GroupView],
        width_of: TextWidth,
        now: Instant,
        cx: &mut Context<TabArea>,
    ) -> impl IntoElement + use<> {
        let identity = SplitIdentity::of_groups(groups.iter().map(|group| group.id));
        let saved: Vec<f64> = groups.iter().map(|group| group.weight).collect();
        let weights = self.weights_shown(&identity, &saved);
        let divider = f64::from(SPLIT_DIVIDER_THICKNESS);
        let widths = sizes(
            &weights,
            available(f64::from(self.width()), groups.len(), divider),
        );
        let look = self.pane_look(groups, cx);
        let mut row = div()
            .flex()
            .flex_row()
            .size_full()
            .on_drag_move(self.divider_mover(identity.clone(), saved.clone(), cx));
        for (index, group) in groups.iter().enumerate() {
            if index > 0 {
                let id = ElementId::NamedInteger("group-divider".into(), index as u64);
                let divider = self
                    .divider(id, &identity, index - 1, &saved, look, cx)
                    .debug_selector(move || format!("group-divider {index}"));
                row = row.child(divider);
            }
            let width = widths[index] as f32;
            let spoken_position = tab_group(index + 1, groups.len(), group.is_focused);
            row = row.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(px(width))
                    .h_full()
                    .child(self.strip(group, spoken_position, width, width_of, now, cx))
                    .child(self.group_body(group, width, look, cx)),
            );
        }
        row
    }

    fn pane_look(&self, groups: &[GroupView], cx: &Context<TabArea>) -> PaneLook {
        let theme = cx.global::<Appearance>().theme;
        let color = |key| theme.interface_color(key, InterfaceSection::TerminalTab);
        let active = saved_workspace(cx).and_then(|it| active_pane(it, self.worktree()));
        let is_split = groups
            .iter()
            .find(|group| group.is_focused)
            .and_then(GroupView::shown_terminal_tab)
            .is_some_and(|tab| !tab.root.is_leaf());
        PaneLook {
            active,
            shows_ring: shows_focus_ring(is_split, groups.len()),
            ring: theme
                .terminal_rgb(TerminalColorKey::FocusRing)
                .map(Hsla::from),
            inactive_opacity: theme.inactive_pane_opacity(),
            background: theme.terminal_background(),
            divider: SplitDividerLook {
                thickness: SPLIT_DIVIDER_THICKNESS,
                line_thickness: SPLIT_LINE_THICKNESS,
                fill: color(InterfaceColorKey::Divider),
                line: color(InterfaceColorKey::Border),
            },
        }
    }

    /// A divider drag's weights while it holds this split, else the saved ones.
    fn weights_shown(&self, identity: &SplitIdentity, saved: &[f64]) -> Vec<f64> {
        self.split_drag
            .as_ref()
            .and_then(|drag| drag.shown_weights(identity, saved))
            .map_or_else(|| saved.to_vec(), <[f64]>::to_vec)
    }

    /// The divider after `index` in its split: dragged to resize the two sides of it,
    /// double clicked to even out the whole split.
    fn divider(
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
                    save_split_weights(&owner, even, area.worktree(), cx);
                }
            }))
    }

    /// What a split's container does as one of its own dividers is dragged.
    fn divider_mover(
        &self,
        identity: SplitIdentity,
        saved: Vec<f64>,
        cx: &mut Context<TabArea>,
    ) -> impl Fn(&DragMoveEvent<DraggedDivider>, &mut gpui::Window, &mut gpui::App) + 'static {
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
                let divider = f64::from(SPLIT_DIVIDER_THICKNESS);
                drag.moved(index, translation, length, divider, &saved);
                cx.notify();
            }
        })
    }

    fn group_body(
        &mut self,
        group: &GroupView,
        width: f32,
        look: PaneLook,
        cx: &mut Context<TabArea>,
    ) -> impl IntoElement + use<> {
        let id = group.id;
        let content = group.shown_tab().and_then(|tab| match tab {
            StripTab::Terminal(tab) => {
                Some(self.pane_node(&tab.root, tab.id, Vec::new(), look, cx))
            }
            StripTab::File { id, .. } => self.file_tab(*id).cloned().map(|view| {
                view.update(cx, |view, _| view.set_width(width));
                view.into_any_element()
            }),
            StripTab::AllChanges { id } => self
                .all_changes_tab(*id)
                .map(|view| view.clone().into_any_element()),
        });
        let holds_panes = group.shown_terminal_tab().is_some();
        let shows_bands = self
            .tab_drag
            .as_ref()
            .is_some_and(|drag| drag.shows_bands(id))
            && can_halve(
                f64::from(width),
                MINIMUM_PANE_LENGTH,
                f64::from(SPLIT_DIVIDER_THICKNESS),
            );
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
                body.capture_any_mouse_down(cx.listener(move |area, _, _, cx| {
                    area.focus_group(id, cx);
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
                        let halves = can_halve(
                            f64::from(event.bounds.size.width),
                            MINIMUM_PANE_LENGTH,
                            f64::from(SPLIT_DIVIDER_THICKNESS),
                        );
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

    fn pane_node(
        &self,
        node: &PaneNode,
        tab: TabId,
        path: Vec<usize>,
        look: PaneLook,
        cx: &mut Context<TabArea>,
    ) -> AnyElement {
        let (axis, children, saved) = match node {
            PaneNode::Terminal(id) => return self.pane(*id, look, cx),
            PaneNode::Split {
                axis,
                children,
                weights,
            } => (*axis, children, aligned_weights(weights, children.len())),
        };
        let identity = SplitIdentity::of_panes(tab, path.clone(), axis, children);
        let weights = self.weights_shown(&identity, &saved);
        // Flex leaves the rest of the length empty where what grows sums to under 1.
        let shares = sizes(&weights, 1.0);
        let mut split = div()
            .flex()
            .size_full()
            .when(axis == SplitAxis::Horizontal, |split| split.flex_row())
            .when(axis == SplitAxis::Vertical, |split| split.flex_col())
            .on_drag_move(self.divider_mover(identity.clone(), saved.clone(), cx));
        for (index, child) in children.iter().enumerate() {
            if index > 0 {
                let name = format!("pane-divider-{tab}-{path:?}-{index}");
                let id = ElementId::Name(name.into());
                let divider = self
                    .divider(id, &identity, index - 1, &saved, look, cx)
                    .debug_selector(move || format!("pane-divider {index}"));
                split = split.child(divider);
            }
            let mut child_path = path.clone();
            child_path.push(index);
            split = split.child(
                div()
                    .flex_basis(px(0.0))
                    .flex_grow(shares[index] as f32)
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.pane_node(child, tab, child_path, look, cx)),
            );
        }
        split.into_any_element()
    }

    /// A terminal faded unless the keyboard is in it, and ringed where the
    /// ring tells it apart.
    fn pane(&self, id: SessionId, look: PaneLook, cx: &mut Context<TabArea>) -> AnyElement {
        let Some(pane) = self.panes.read(cx).pane(id).cloned() else {
            return div().into_any_element();
        };
        let is_active = look.active == Some(id);
        let fades = !is_active && look.inactive_opacity < 1.0;
        let marks = FocusMarks {
            fade: fades.then(|| look.background.opacity(1.0 - look.inactive_opacity)),
            ring: look.ring.filter(|_| is_active && look.shows_ring),
        };
        pane.update(cx, |pane, _| pane.set_focus_marks(marks));
        pane.into_any_element()
    }
}

/// How far the pointer moved along a split's axis, and the split's length.
fn along(axis: SplitAxis, moved: Point<Pixels>, size: Size<Pixels>) -> (f64, f64) {
    match axis {
        SplitAxis::Horizontal => (f64::from(moved.x), f64::from(size.width)),
        SplitAxis::Vertical => (f64::from(moved.y), f64::from(size.height)),
    }
}

/// One band down a group's edge, lit while the pointer is over it.
fn band(
    placement: TabPlacement,
    lit: Option<Band>,
    group: GroupId,
    color: Hsla,
) -> impl IntoElement {
    let is_lit = lit == Some(Band { group, placement });
    let edge = div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(1.0))
        .bg(color.opacity(if is_lit {
            LIT_BAND_EDGE_OPACITY
        } else {
            BAND_EDGE_OPACITY
        }));
    let edge = match placement {
        TabPlacement::Before => edge.right_0(),
        TabPlacement::After => edge.left_0(),
    };
    let strip = div()
        .debug_selector(move || format!("band {placement:?}"))
        .id(match placement {
            TabPlacement::Before => "band-before",
            TabPlacement::After => "band-after",
        })
        .role(Role::Group)
        .aria_label(new_tab_group_band(placement))
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(DROP_BAND_WIDTH))
        .flex()
        .items_center()
        .justify_center()
        .bg(color.opacity(if is_lit {
            LIT_BAND_OPACITY
        } else {
            BAND_OPACITY
        }))
        .child(edge)
        .child(
            svg()
                .path(Icon::Plus.path())
                .size(px(BAND_GLYPH_SIZE))
                .text_color(color.opacity(if is_lit { 1.0 } else { BAND_GLYPH_OPACITY })),
        );
    match placement {
        TabPlacement::Before => strip.left_0(),
        TabPlacement::After => strip.right_0(),
    }
}
