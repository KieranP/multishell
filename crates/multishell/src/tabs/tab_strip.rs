//! The strip over each group: its tabs, the arrows when they overflow, and its
//! buttons. See docs/design/tabs-and-groups/tab-strip.md.

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, DragMoveEvent, ElementId, IntoElement, Role, ScrollEvent, div, point,
    prelude::*, px,
};
use multishell_core::model::tabs::GroupId;
use multishell_core::shared::layout::TabPlacement;
use multishell_ui::appearance::Appearance;
use multishell_ui::components::icon_glyph::icon_glyph;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::row_insertion::upright_insertion_line;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, HAIRLINE_THICKNESS, Metrics};
use multishell_ui::text_width::TextWidth;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};
use uuid::Uuid;

use super::strip_buttons::StripButtons;
use super::strip_content::StripContent;
use super::strip_layout::{Overflow, StripEnd, StripFit, fit};
use super::strip_scroll::movement_left_out;
use super::tab_area::{TabArea, focus_group};
use super::tab_drag::{DraggedTab, TabLook};
use super::tab_drops::TabDrop;
use super::tab_face::TabFace;
use crate::words::t;

pub(super) fn element_id(part: &'static str, tab_or_group: Uuid) -> ElementId {
    ElementId::NamedChild(Arc::new(ElementId::Uuid(tab_or_group)), part.into())
}

impl TabArea {
    pub(super) fn strip(
        &self,
        content: &StripContent,
        width_of: TextWidth,
        now: Instant,
        cx: &mut Context<TabArea>,
    ) -> impl IntoElement + use<> {
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let group = &content.group;
        let fit = fit(content.width, group.tabs.len(), metrics);
        let scroll = self
            .strips
            .get(&group.id)
            .map(|strip| strip.handle.clone())
            .unwrap_or_default();
        let overflow = Overflow::new(
            content.travelled,
            fit.viewport,
            fit.layout.content_width(fit.count),
        );
        let strip_ids = group.tab_ids();
        let is_shuffling = self
            .tab_drag
            .as_ref()
            .is_some_and(|drag| drag.is_shuffling(&strip_ids));

        let tabs: Vec<AnyElement> = group
            .tabs
            .iter()
            .zip(&content.tabs)
            .map(|(tab, tab_content)| {
                let face = TabFace {
                    is_shown: group.shown == Some(tab.id()),
                    is_in_focused_group: group.is_focused,
                    look: self
                        .tab_drag
                        .as_ref()
                        .map_or(TabLook::Resting, |drag| drag.look(tab.id(), is_shuffling)),
                    displacement: self.slides.displacement(tab.id(), now),
                };
                self.tab(
                    tab,
                    tab_content,
                    &strip_ids,
                    face,
                    fit,
                    theme,
                    metrics,
                    width_of,
                    cx,
                )
                .into_any_element()
            })
            .collect();
        let insertion_line = self.tab_drag.as_ref().and_then(|drag| {
            let mut tabs = group.tabs.iter().enumerate();
            let boundary = tabs.find_map(|(index, tab)| {
                let placement = drag.insertion_placement(tab.id(), is_shuffling)?;
                Some(index + usize::from(placement == TabPlacement::After))
            })?;
            let color =
                theme.interface_color(InterfaceColorKey::Selection, InterfaceSection::TabBar);
            let x = fit.layout.content_width(boundary);
            Some(upright_insertion_line(x, color))
        });
        let group_id = group.id;
        let moving_ids = strip_ids.clone();
        let moving_scroll = scroll.clone();
        let turned_scroll = scroll.clone();
        let row = div()
            .id(element_id("tabs", group_id.uuid()))
            .role(Role::TabList)
            .when_some(content.spoken_position.clone(), |row, position| {
                row.aria_label(position)
            })
            .flex()
            .flex_row()
            .h_full()
            .children(tabs)
            .children(insertion_line)
            .on_drag_move(
                cx.listener(move |area, event: &DragMoveEvent<DraggedTab>, _, cx| {
                    area.drag_moved(event, &moving_ids, &moving_scroll, fit, cx);
                }),
            );
        let border = theme.interface_color(InterfaceColorKey::Border, InterfaceSection::TabBar);
        let hairline = || {
            div()
                .absolute()
                .left_0()
                .right_0()
                .h(px(HAIRLINE_THICKNESS))
                .bg(border)
        };
        let shown = group.shown_terminal_tab().map(|tab| tab.id);

        div()
            .id(element_id("strip", group_id.uuid()))
            .relative()
            .flex()
            .flex_row()
            .flex_none()
            .w_full()
            .h(px(metrics.tab_height()))
            .bg(theme.interface_color(InterfaceColorKey::Background, InterfaceSection::TabBar))
            // Under the tabs, so the shown one's fill covers it and joins its content.
            .child(hairline().bottom_0())
            .map(|strip| {
                if fit.layout.scrolls {
                    strip
                        .child(self.arrow(
                            StripEnd::Leading,
                            group_id,
                            overflow,
                            fit,
                            theme,
                            metrics,
                            cx,
                        ))
                        .child(
                            row.w(px(fit.viewport))
                                .flex_none()
                                .overflow_x_scroll()
                                .track_scroll(&scroll)
                                .on_scroll(cx.listener(
                                    move |area, turn: &ScrollEvent, window, cx| {
                                        let turned = turn.delta.pixel_delta(window.line_height());
                                        let left_out = point(movement_left_out(turned), px(0.0));
                                        turned_scroll.set_offset(turned_scroll.offset() + left_out);
                                        if let Some(strip) = area.strips.get_mut(&group_id) {
                                            strip.glide = None;
                                        }
                                        cx.notify();
                                    },
                                )),
                        )
                        .child(self.arrow(
                            StripEnd::Trailing,
                            group_id,
                            overflow,
                            fit,
                            theme,
                            metrics,
                            cx,
                        ))
                } else {
                    strip.child(row.flex_none())
                }
            })
            .child(self.strip_buttons(
                StripButtons {
                    group: group_id,
                    shown,
                    shows_splits: fit.shows_splits,
                    is_focused_group: group.is_focused,
                    hovered_split: content.hovered_split,
                },
                &content.shortcuts,
                theme,
                metrics,
                cx,
            ))
            .child(
                div()
                    .id(element_id("strip-end", group_id.uuid()))
                    .debug_selector(move || format!("strip-end {group_id}"))
                    .flex_1()
                    .h_full()
                    .on_click(cx.listener(move |area, _, window, cx| {
                        focus_group(group_id, cx);
                        area.take_keyboard(window, cx);
                    })),
            )
            .child(hairline().top_0())
            .on_drop(cx.listener(move |area, dragged: &DraggedTab, window, cx| {
                let DraggedTab(dragged) = dragged;
                let insertion = area
                    .tab_drag
                    .as_ref()
                    .and_then(|drag| drag.insertion)
                    .filter(|insertion| strip_ids.contains(&insertion.tab));
                let drop = match insertion {
                    _ if strip_ids.contains(dragged) => TabDrop::OwnStrip,
                    Some(insertion) => TabDrop::Tab(insertion.tab, insertion.placement),
                    None => TabDrop::Strip(group_id),
                };
                area.drop_tab(drop, window, cx);
            }))
    }

    /// One end's arrow, drawn only where there are tabs past it. Its room is
    /// kept either way, so the tabs stay put as an end runs out.
    #[expect(
        clippy::too_many_arguments,
        reason = "the strip works out what its ends share"
    )]
    fn arrow(
        &self,
        end: StripEnd,
        group: GroupId,
        overflow: Overflow,
        fit: StripFit,
        theme: &Theme,
        metrics: Metrics,
        cx: &mut Context<TabArea>,
    ) -> impl IntoElement + use<> {
        let gutter = div().flex_none().w(px(fit.gutter)).h_full();
        if !overflow.has_tabs_past(end) || fit.gutter <= 0.0 {
            return gutter.id(match end {
                StripEnd::Leading => "tab-strip-leading-gutter",
                StripEnd::Trailing => "tab-strip-trailing-gutter",
            });
        }
        let icon = match end {
            StripEnd::Leading => Icon::ArrowLeft,
            StripEnd::Trailing => Icon::ArrowRight,
        };
        let resting =
            theme.interface_color(InterfaceColorKey::TextSecondary, InterfaceSection::TabBar);
        gutter
            .id(match end {
                StripEnd::Leading => "tab-strip-leading-arrow",
                StripEnd::Trailing => "tab-strip-trailing-arrow",
            })
            .debug_selector(move || format!("tab-strip-arrow {end:?}"))
            .flex()
            .items_center()
            .justify_center()
            .child(icon_glyph(icon, metrics.body_size(), resting))
            .role(Role::Button)
            .aria_label(match end {
                StripEnd::Leading => t!("tab-more-left"),
                StripEnd::Trailing => t!("tab-more-right"),
            })
            .with_tooltip(match end {
                StripEnd::Leading => t!("tab-scroll-left"),
                StripEnd::Trailing => t!("tab-scroll-right"),
            })
            .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
            .on_click(cx.listener(move |area, _, _, cx| area.scroll_past(group, end, fit, cx)))
    }
}
