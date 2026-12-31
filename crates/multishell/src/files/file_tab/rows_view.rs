//! A file tab's rows as one list, each holding a column or two, with its scroll bars and what the
//! mouse does over them.

use gpui::{
    AnyElement, App, Axis, Context, Div, Entity, Hsla, IntoElement, MouseButton, ScrollEvent,
    Window, div, prelude::*, px, relative, transparent_black, uniform_list,
};
use multishell_ui::components::scroll_bar::{ScrollExtent, Scrollable, scroll_bar};

use super::super::diff::row_gaps::Slot;
use super::super::diff_view::{
    Column, RowsLook, SPLIT_DIVIDER_WIDTH, VERTICAL_INSET, gap, row, step_announcement,
};
use super::super::drag_selecting::drag_follower;
use super::FileTab;

pub(super) const SCROLL_BAR: &str = "file-tab-scroll-bar";
const SIDEWAYS_SCROLL_BAR: &str = "file-tab-sideways-scroll-bar";

/// A file tab's text moved sideways, which its list knows nothing of.
#[derive(Clone)]
struct SidewaysText {
    view: Entity<FileTab>,
    furthest: f32,
}

impl Scrollable for SidewaysText {
    fn extent(&self, cx: &App) -> ScrollExtent {
        ScrollExtent {
            offset: self.view.read(cx).offset_x,
            furthest: self.furthest,
        }
    }

    fn scroll_to(&self, offset: f32, cx: &mut App) {
        self.view.update(cx, |view, cx| {
            view.offset_x = offset;
            cx.notify();
        });
    }
}

impl FileTab {
    /// One list of rows, each holding a column or two, scrolled sideways
    /// by hand so the gutter stays put.
    pub(super) fn rows_view(
        &self,
        columns: Vec<Column>,
        mut look: RowsLook,
        furthest_offset_x: f32,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) -> AnyElement {
        let count = columns
            .iter()
            .map(|column| column.rows.len())
            .max()
            .unwrap_or(0);
        // One line down the whole tab: a see-through one would darken over the rows'.
        let divider = std::mem::replace(&mut look.colors.divider, transparent_black());
        let is_split = columns.len() > 1;
        let gaps = self.cards.gaps.clone();
        let slot_count = count + gaps.slot_count();
        let for_rows = (columns.clone(), look.clone());
        let mut list = uniform_list("file-rows", slot_count, move |range, _, _| {
            let (columns, look) = &for_rows;
            range
                .map(|slot| match gaps.at(slot) {
                    Slot::Row(index) => row(index, columns, look).into_any_element(),
                    Slot::Gap { after_row, .. } => gap(after_row, columns, look).into_any_element(),
                })
                .collect::<Vec<_>>()
        })
        .map(|list| match self.cards_over_rows(cx) {
            Some(cards) => list.with_decoration(cards),
            None => list,
        })
        .track_scroll(&self.list)
        .size_full()
        .py(px(VERTICAL_INSET));
        // A sideways swipe moves the text, not the rows.
        list.style().restrict_scroll_to_axis = Some(true);
        let stepped_line = look
            .stepped
            .as_ref()
            .filter(|_| look.is_screen_reader_on)
            .and_then(|stepped| step_announcement(&columns, stepped.start));
        let view = cx.entity();
        let sideways = SidewaysText {
            view: view.clone(),
            furthest: furthest_offset_x,
        };
        let thumb = look.colors.scroll_thumb();
        let upright_bar = scroll_bar(
            SCROLL_BAR,
            Axis::Vertical,
            self.list.clone(),
            thumb,
            window,
            cx,
        );
        let sideways_bar = scroll_bar(
            SIDEWAYS_SCROLL_BAR,
            Axis::Horizontal,
            sideways,
            thumb,
            window,
            cx,
        );
        div()
            .id("file-rows-area")
            .relative()
            .size_full()
            .bg(look.colors.background())
            .cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(FileTab::press_rows))
            .on_mouse_down(MouseButton::Right, cx.listener(FileTab::press_for_menu))
            .on_mouse_move(cx.listener(FileTab::hover_gutter))
            .on_hover(cx.listener(|view, is_hovered: &bool, _, cx| {
                if !is_hovered {
                    view.leave_gutter(cx);
                }
            }))
            .when(is_split, |area| area.child(divider_behind_rows(divider)))
            .child(list)
            .child(drag_follower(view))
            // Over the rows, so it hears a gesture before their list scrolls by it.
            .child(div().absolute().inset_0().on_scroll(cx.listener(
                move |view, event: &ScrollEvent, _, cx| {
                    view.wheel(event, look.row_height, cx);
                },
            )))
            .children(stepped_line)
            .child(upright_bar)
            .child(sideways_bar)
            .into_any_element()
    }

    /// A sideways gesture moves the text and is kept from the rows' list, which
    /// would take its stray vertical movement.
    fn wheel(&mut self, event: &ScrollEvent, row_height: f32, cx: &mut Context<FileTab>) {
        let now = cx.background_executor().now();
        let Some(sideways) = self.wheel_axis.sideways_movement(event, row_height, now) else {
            return;
        };
        cx.stop_propagation();
        if self.scroll_sideways_by(-sideways) {
            cx.notify();
        }
    }
}

/// A split's divider from the tab's top to its bottom, however few its rows.
fn divider_behind_rows(color: Hsla) -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .w(relative(0.5))
        .border_r(px(SPLIT_DIVIDER_WIDTH))
        .border_color(color)
}
