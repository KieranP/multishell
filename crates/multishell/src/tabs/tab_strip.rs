//! The strip over each group: its tabs, the arrows when they overflow, and its
//! buttons. See docs/design/tabs-and-groups/tab-strip.md.

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, App, ClickEvent, Context, DragMoveEvent, ElementId, FontWeight, IntoElement,
    MouseButton, MouseDownEvent, Pixels, Point, Role, ScrollEvent, ScrollHandle, SharedString, div,
    point, prelude::*, px,
};

use multishell_core::model::tabs::{GroupId, TabId};
use multishell_core::shared::layout::TabPlacement;
use multishell_ui::appearance::{Appearance, MEDIUM_WEIGHT};
use multishell_ui::components::empty_drag_preview::EmptyDragPreview;
use multishell_ui::components::glyph_button::{
    GlyphButtonColors, GlyphButtonSize, sized_glyph_button,
};
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::middle_cut_text::middle_cut_text;
use multishell_ui::components::row_insertion::upright_insertion_line;
use multishell_ui::components::screen_reader::undrawn_button;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{GLYPH_BUTTON_CORNER_RADIUS, HAIRLINE_THICKNESS, Metrics};
use multishell_ui::text_width::{TextFace, TextWidth, truncated_line_floor};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};
use uuid::Uuid;

use super::strip_buttons::StripButtons;
use super::strip_content::{StripContent, TabContent};
use super::strip_layout::{Overflow, StripEnd, TabStripLayout, TabStripWidths};
use super::strip_metrics::{
    TAB_ITEM_GAP, TAB_SIDE_INSET, tab_close_button_side, tab_fixed_parts_width, tab_max_width,
    tab_min_width,
};
use super::tab_area::{GroupView, StripTab, TabArea, TabDrop};
use super::tab_drag::{DraggedTab, Insertion, TabLook};
use super::tab_glyph::{TabGlyphColors, glyph, tab_glyph};
use super::tab_menus::OpenTabMenu;
use crate::agent_launch::agent_display_name;
use crate::review_comments::count_badge::{
    review_count_badge, review_count_badge_width, spoken_with_pending,
};
use crate::spoken::{SpokenTab, all_changes_tab, file_tab, terminal_tab};
use crate::words::t;

/// Every group's shown tab draws its X, and any tab under the pointer.
fn shows_close_button(is_shown: bool, is_hovered: bool) -> bool {
    is_shown || is_hovered
}

/// A tab behind the shown one lights under the pointer; the shown tab is
/// already filled.
fn is_washed(is_shown: bool, is_hovered: bool) -> bool {
    is_hovered && !is_shown
}

/// Its text is the text colour only where the keyboard is: the focused
/// group's shown tab.
fn is_text_lit(is_shown: bool, is_in_focused_group: bool) -> bool {
    is_shown && is_in_focused_group
}

/// A file's or All changes' title is drawn whole, or cut to no less than
/// `floor`, as a badge beside it may leave it only a letter or two.
fn is_title_drawn(width: f32, room: f32, floor: f32) -> bool {
    width <= room || room >= floor
}

/// What a screen reader calls the tab.
fn spoken_name(tab: &StripTab, content: &TabContent, is_shown: bool) -> String {
    let title = &content.title;
    let name = match tab {
        StripTab::Terminal(terminal) => terminal_tab(SpokenTab {
            title,
            is_shown,
            is_split: !terminal.root.is_leaf(),
            state: content.state,
            agent_name: content.agent.as_deref().map(agent_display_name).as_deref(),
        }),
        StripTab::File { .. } => file_tab(title, is_shown, content.change),
        StripTab::AllChanges { .. } => all_changes_tab(title, is_shown),
    };
    spoken_with_pending(&name, content.pending_comments)
}

pub(super) fn element_id(part: &'static str, tab_or_group: Uuid) -> ElementId {
    ElementId::NamedChild(Arc::new(ElementId::Uuid(tab_or_group)), part.into())
}

/// One strip's measurements, worked out once a render.
#[derive(Clone, Copy)]
pub(super) struct StripFit {
    layout: TabStripLayout,
    shows_splits: bool,
    /// Each end's arrow gutter; zero for a strip that fits.
    gutter: f32,
    /// What the tabs are seen through.
    viewport: f32,
    count: usize,
}

/// What one tab is drawn from, besides the tab.
#[derive(Clone, Copy)]
struct TabFace {
    is_shown: bool,
    is_in_focused_group: bool,
    look: TabLook,
    /// How far right of its place it is drawn.
    displacement: f32,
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
                        area.focus_group(group_id, cx);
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

    /// A tab newly shown, from the keyboard or just opened, glides to the middle of a
    /// strip too full to show it; a strip only now too full has it there at once.
    pub(super) fn reveal_shown_tab(
        &mut self,
        group: &GroupView,
        fit: StripFit,
        now: Instant,
        cx: &App,
    ) -> ScrollHandle {
        let scroll = self.strips.entry(group.id).or_default();
        if !fit.layout.scrolls {
            (scroll.revealed, scroll.glide) = (None, None);
            return scroll.handle.clone();
        }
        let index = group
            .tabs
            .iter()
            .position(|tab| group.shown == Some(tab.id()));
        if let Some(index) = index.filter(|_| scroll.revealed != group.shown) {
            let offset = fit.layout.offset_centring(index, fit.viewport, fit.count);
            if scroll.revealed.is_some() && !cx.reduce_motion() {
                scroll.glide_to(offset, now);
            } else {
                scroll.glide = None;
                scroll.set_offset(offset);
            }
            scroll.revealed = group.shown;
        }
        scroll.follow_glide(now);
        scroll.handle.clone()
    }

    /// Over its own strip the dragged tab moves as the pointer passes each
    /// neighbour; over another, the strip marks where it would land.
    fn drag_moved(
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
            .flatten();
        let Some((index, placement)) = target else {
            if let Some(drag) = self.tab_drag.as_mut()
                && drag.insertion.is_some_and(|it| strip.contains(&it.tab))
            {
                drag.insertion = None;
                cx.notify();
            }
            return;
        };
        let anchor = strip[index];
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

    #[expect(
        clippy::too_many_arguments,
        reason = "the strip works out what its tabs share"
    )]
    fn tab(
        &self,
        tab: &StripTab,
        content: &TabContent,
        strip: &[TabId],
        face: TabFace,
        fit: StripFit,
        theme: &Theme,
        metrics: Metrics,
        width_of: TextWidth,
        cx: &mut Context<TabArea>,
    ) -> impl IntoElement + use<> {
        let id = tab.id();
        let terminal = match tab {
            StripTab::Terminal(tab) => Some(tab.clone()),
            StripTab::File { .. } | StripTab::AllChanges { .. } => None,
        };
        let is_shown = face.is_shown;
        let is_hovered = content.is_hovered;
        let section = match (is_shown, &terminal) {
            (true, Some(_)) => InterfaceSection::TerminalTab,
            (true, None) => InterfaceSection::FileTab,
            (false, _) => InterfaceSection::TabBar,
        };
        let color = |key| theme.interface_color(key, section);
        let text_color = if is_text_lit(is_shown, face.is_in_focused_group) {
            color(InterfaceColorKey::Text)
        } else {
            color(InterfaceColorKey::TextSecondary)
        };
        let border = theme.interface_color(InterfaceColorKey::Border, InterfaceSection::TabBar);
        let side = || {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .w(px(HAIRLINE_THICKNESS))
                .bg(border)
        };
        let renaming = self
            .rename
            .as_ref()
            .filter(|rename| rename.tab == id)
            .map(|rename| rename.field.clone());
        let tab_title = content.title.clone();
        let path = match tab {
            StripTab::File { path, .. } => Some(path.clone()),
            StripTab::Terminal(_) | StripTab::AllChanges { .. } => None,
        };
        let is_struck = content.is_file_gone;
        let pending_comments = content.pending_comments;
        let weight = if is_shown {
            MEDIUM_WEIGHT
        } else {
            FontWeight::NORMAL
        };
        let draws_title = terminal.is_some() || {
            let badge = match pending_comments {
                0 => 0.0,
                pending => TAB_ITEM_GAP + review_count_badge_width(pending, metrics, width_of),
            };
            let room = fit.layout.tab_width - tab_fixed_parts_width(metrics) - badge;
            let size = metrics.secondary();
            let width = width_of(&tab_title, TextFace::Interface(weight), size);
            is_title_drawn(width, room, truncated_line_floor(size))
        };
        let title = match renaming.clone() {
            Some(field) => div().flex_1().min_w_0().child(field).into_any_element(),
            // Its place is kept undrawn, so the gaps on both its sides stay.
            None if !draws_title => div().into_any_element(),
            None => div()
                .debug_selector(|| format!("tab-title {tab_title}"))
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .when(is_struck, |title| title.line_through())
                .child(middle_cut_text(tab_title.clone()))
                .into_any_element(),
        };
        let strip = strip.to_vec();
        let rename_button = terminal.clone().map(|terminal| {
            undrawn_button(
                "rename",
                t!("action-rename-spoken"),
                cx.listener(move |area, _: &(), window, cx| {
                    area.begin_renaming(&terminal, is_shown, window, cx);
                }),
            )
        });
        let ring = color(InterfaceColorKey::Background);
        let wash = is_washed(is_shown, is_hovered)
            .then(|| theme.interface_color(InterfaceColorKey::Fill, InterfaceSection::TabBar));
        let colors = TabGlyphColors {
            glyph: text_color,
            ring,
            wash,
        };
        let glyph = tab_glyph(tab, content, colors, theme, metrics, cx);

        div()
            .id(element_id("tab", id.uuid()))
            .debug_selector(|| format!("tab {tab_title}"))
            .role(Role::Tab)
            .aria_label(spoken_name(tab, content, is_shown))
            .aria_selected(is_shown)
            .when_some(path, |tab, path| tab.with_tooltip(path))
            .relative()
            .left(px(face.displacement))
            .flex_none()
            .w(px(fit.layout.tab_width))
            .h_full()
            .overflow_hidden()
            .opacity(face.look.opacity())
            .when(is_shown, |tab| {
                tab.bg(ring).child(side().left_0()).child(side().right_0())
            })
            .when_some(wash, |tab, wash| {
                // Short of the strip's bottom hairline, which runs under every tab
                // but the shown one.
                tab.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .bottom(px(HAIRLINE_THICKNESS))
                        .bg(wash),
                )
            })
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(TAB_ITEM_GAP))
                    .px(px(TAB_SIDE_INSET))
                    .text_size(px(metrics.secondary()))
                    .font_weight(weight)
                    .text_color(text_color)
                    .child(glyph)
                    .child(title)
                    .children(review_count_badge(pending_comments, theme, metrics))
                    .child(div().flex_1().min_w_0())
                    .when(renaming.is_none(), |face| {
                        face.child(close_button(
                            id,
                            shows_close_button(is_shown, is_hovered),
                            theme,
                            section,
                            metrics,
                            cx,
                        ))
                    }),
            )
            .on_hover(cx.listener(move |area, hovered: &bool, _, cx| {
                let was = area.hovered;
                if *hovered {
                    area.hovered = Some(id);
                } else if area.hovered == Some(id) {
                    area.hovered = None;
                }
                if area.hovered != was {
                    cx.notify();
                }
            }))
            .on_aux_click(cx.listener(move |area, event: &ClickEvent, window, cx| {
                if event.is_middle_click() {
                    area.close_tab(id, window, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |area, event: &MouseDownEvent, _, cx| {
                    area.open_menu(
                        OpenTabMenu::Tab {
                            tab: id,
                            at: event.position,
                        },
                        cx,
                    );
                }),
            )
            // While renaming, a click or drag in the field places the caret or
            // selects; showing the tab would take the keyboard and commit.
            .when(renaming.is_none(), |tab| {
                tab.children(rename_button)
                    .on_click(cx.listener(move |area, event: &ClickEvent, window, cx| {
                        if let (2, Some(terminal)) = (event.click_count(), terminal.as_ref()) {
                            area.begin_renaming(terminal, is_shown, window, cx);
                        } else {
                            area.show_tab(id, cx);
                            area.take_keyboard(window, cx);
                        }
                    }))
                    .on_drag(DraggedTab(id), {
                        let area = cx.entity();
                        move |_, _, _, cx| {
                            area.update(cx, |area, _| area.begin_tab_drag(id, &strip));
                            cx.new(|_| EmptyDragPreview)
                        }
                    })
            })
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
            .child(glyph(icon, metrics.body_size(), resting))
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
            .on_click(cx.listener(move |area, _, _, cx| area.step(group, end, fit, cx)))
    }

    /// Scrolls by the tab that end clips, else the next one past it.
    fn step(&mut self, group: GroupId, end: StripEnd, fit: StripFit, cx: &mut Context<TabArea>) {
        let Some(strip) = self.strips.get_mut(&group) else {
            return;
        };
        let layout = fit.layout;
        let Some(index) = layout.step_target(end, strip.offset(), fit.viewport, fit.count) else {
            return;
        };
        let offset = layout.offset_revealing(index, end, fit.viewport, fit.count);
        if cx.reduce_motion() {
            strip.set_offset(offset);
        } else {
            strip.glide_to(offset, cx.background_executor().now());
        }
        cx.notify();
    }
}

/// How far the tabs have scrolled. A strip that fits does not track its
/// scroller, which keeps whatever offset it had when the strip last scrolled.
pub(super) fn travelled(scroll: &ScrollHandle, fit: StripFit) -> f32 {
    if fit.layout.scrolls {
        -f32::from(scroll.offset().x)
    } else {
        0.0
    }
}

pub(super) fn fit(width: f32, count: usize, metrics: Metrics) -> StripFit {
    let widths = TabStripWidths::at(metrics);
    let available = widths.tabs_available(width);
    let layout = TabStripLayout::new(
        available,
        count,
        tab_min_width(metrics),
        tab_max_width(metrics),
    );
    let (gutter, viewport) = if layout.scrolls {
        (
            widths.arrow_gutter(available),
            widths.scrolling_viewport(available),
        )
    } else {
        (0.0, available)
    };
    StripFit {
        layout,
        shows_splits: widths.shows_splits(width),
        gutter,
        viewport,
        count,
    }
}

/// What GPUI leaves out of a turn over a row that scrolls sideways alone: it
/// takes the sideways part of any turn that has one, however small.
fn movement_left_out(turned: Point<Pixels>) -> Pixels {
    let is_mostly_vertical = turned.y.abs() > turned.x.abs();
    match is_mostly_vertical && turned.x != px(0.0) {
        true => turned.y - turned.x,
        false => px(0.0),
    }
}

/// The X on a tab, its room kept while it is hidden so the title never shifts.
fn close_button(
    id: TabId,
    is_visible: bool,
    theme: &Theme,
    section: InterfaceSection,
    metrics: Metrics,
    cx: &mut Context<TabArea>,
) -> impl IntoElement + use<> {
    let side = tab_close_button_side(metrics);
    let button_id = SharedString::from(format!("close-tab {id}"));
    if !is_visible {
        return div().id(button_id).flex_none().size(px(side));
    }
    let size = GlyphButtonSize {
        side,
        glyph_side: metrics.small(),
        line_width: None,
    };
    // The strip's fill, as a terminal tab's section has none.
    let hover_fill = theme.interface_color(InterfaceColorKey::Fill, InterfaceSection::TabBar);
    let colors = GlyphButtonColors {
        glyph: theme.interface_color(InterfaceColorKey::TextSecondary, section),
        hovered_glyph: theme.interface_color(InterfaceColorKey::Text, section),
        hover_fill,
    };
    sized_glyph_button(button_id, Icon::Close, size, colors)
        .debug_selector(|| "close-tab".to_owned())
        .role(Role::Button)
        .aria_label(t!("tab-close"))
        .with_tooltip(t!("tab-close"))
        .on_click(cx.listener(move |area, _, window, cx| {
            cx.stop_propagation();
            area.close_tab(id, window, cx);
        }))
}

#[cfg(test)]
mod tests {
    use multishell_git::ChangeKind;

    use super::*;

    #[test]
    fn the_shown_tab_always_draws_its_close_button_and_others_only_under_the_pointer() {
        assert!(shows_close_button(true, false));
        assert!(shows_close_button(true, true));
        assert!(shows_close_button(false, true));
        assert!(!shows_close_button(false, false));
    }

    #[test]
    fn only_the_focused_groups_shown_tab_takes_the_text_colour() {
        assert!(is_text_lit(true, true));
        assert!(!is_text_lit(true, false));
        assert!(!is_text_lit(false, true));
    }

    #[test]
    fn a_files_title_is_drawn_whole_or_cut_to_its_floor_and_else_not_at_all() {
        assert!(is_title_drawn(20.0, 20.0, 36.0));
        assert!(is_title_drawn(90.0, 36.0, 36.0));
        assert!(!is_title_drawn(90.0, 35.0, 36.0));
        assert!(!is_title_drawn(20.0, 19.0, 36.0));
    }

    #[test]
    fn only_a_tab_behind_the_shown_one_washes_under_the_pointer() {
        assert!(is_washed(false, true));
        assert!(!is_washed(true, true));
        assert!(!is_washed(false, false));
    }

    #[test]
    fn a_tabs_spoken_name_ends_in_its_comments_to_send_only_where_it_has_some() {
        let content = |pending_comments| TabContent {
            title: "a.rs".to_owned(),
            is_hovered: false,
            state: None,
            agent: None,
            is_action: false,
            change: Some(ChangeKind::Modified),
            is_file_gone: false,
            pending_comments,
        };
        let file = StripTab::File {
            id: TabId::new(),
            title: "a.rs".to_owned(),
            path: "src/a.rs".to_owned(),
        };
        let all_changes = StripTab::AllChanges { id: TabId::new() };

        assert_eq!(
            spoken_name(&file, &content(0), true),
            "file a.rs, selected, modified"
        );
        assert_eq!(
            spoken_name(&file, &content(2), false),
            "file a.rs, modified, 2 comments to send"
        );
        assert_eq!(
            spoken_name(&all_changes, &content(1), false),
            "a.rs, tab, 1 comment to send"
        );
    }
}
