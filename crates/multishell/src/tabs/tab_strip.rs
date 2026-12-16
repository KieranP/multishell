//! The strip over each group: its tabs, arrows when they overflow, and New
//! Tab and the splits. See Docs/design/tabs-and-groups/tab-strip.md.

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, DragMoveEvent, ElementId, FontWeight, Hsla,
    IntoElement, MouseButton, MouseDownEvent, Role, ScrollHandle, Svg, div, prelude::*, px, svg,
};

use multishell_core::model::settings::{ShortcutCommand, ShortcutOverrides};
use multishell_core::model::tabs::{GroupId, TabId, TerminalTab};
use multishell_core::shared::layout::{SplitAxis, TabPlacement};
use multishell_daemon::SessionState;

use super::strip_layout::{Overflow, StripEnd, TabStripLayout};
use super::tab_area::{GroupView, StripTab, TabArea, TabDrop};
use super::tab_drag::{DraggedTab, Insertion, TabLook};
use super::tab_menus::OpenTabMenu;
use super::tab_state::{clear_target_reach, dot_color_key, dot_kind};
use crate::agent_launch::agent_display_name;
use crate::agents::{PaneMark, agent_at_prompt, pane_mark};
use crate::appearance::{Appearance, MEDIUM_WEIGHT};
use crate::components::context_menu::MenuButton;
use crate::components::corner_badge::{CornerBadgeLayout, with_corner_badge};
use crate::components::empty_drag_preview::EmptyDragPreview;
use crate::components::middle_cut_text::middle_cut_text;
use crate::components::row_insertion::upright_insertion_line;
use crate::components::screen_reader::undrawn_button;
use crate::components::state_dot::state_dot;
use crate::components::tooltip::WithTooltip;
use crate::files::change_color_key;
use crate::icons::{Icon, SPLIT_ASPECT_RATIO};
use crate::menus::{keys_in_parentheses, shortcuts_in_force};
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, HAIRLINE_THICKNESS, MENU_CHEVRON_GAP, Metrics, TAB_ITEM_GAP,
    TAB_SIDE_INSET,
};
use crate::review_comments::count_badge::{
    review_count_badge, review_count_badge_width, spoken_with_pending,
};
use crate::review_comments::{pending_count, pending_count_on};
use crate::spoken::{SpokenTab, all_changes_tab, file_tab, state_name, terminal_tab};
use crate::text_width::{TextFace, TextWidth, truncated_line_floor};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;
use crate::workspace_state::saved_workspace;

/// Clear space SF Symbols leaves beside the New Tab plus and its chevron.
const PLUS_SIDE_SPACE: f32 = 1.0;
const CHEVRON_SIDE_SPACE: f32 = 1.0;
const DISABLED_SPLIT_OPACITY: f32 = 0.5;
const NEW_TAB_BUTTON_GROUP: &str = "new-tab-button";
const CLOSE_BUTTON_GROUP: &str = "close-tab-button";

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

/// The keys act on the focused group, so only its buttons name them.
fn split_help(axis: SplitAxis, is_focused_group: bool, shortcuts: &ShortcutOverrides) -> String {
    let command = match axis {
        SplitAxis::Horizontal => ShortcutCommand::SplitRight,
        SplitAxis::Vertical => ShortcutCommand::SplitDown,
    };
    let keys = keys_in_parentheses(command, shortcuts);
    match (axis, is_focused_group) {
        (SplitAxis::Horizontal, true) => t!("tab-split-right-here", keys = keys),
        (SplitAxis::Vertical, true) => t!("tab-split-down-here", keys = keys),
        (SplitAxis::Horizontal, false) => t!("tab-split-right-in-group"),
        (SplitAxis::Vertical, false) => t!("tab-split-down-in-group"),
    }
}

/// Every New Tab item opens in its group; the focused one need not say so.
fn new_tab_help(is_focused_group: bool) -> String {
    if is_focused_group {
        t!("tab-new")
    } else {
        t!("tab-new-in-group")
    }
}

fn element_id(part: &'static str, tab: TabId) -> ElementId {
    ElementId::NamedChild(Arc::new(ElementId::Uuid(tab.uuid())), part.into())
}

/// One strip's measurements, worked out once a render.
#[derive(Clone, Copy)]
struct StripFit {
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
    /// Which agent the tab draws the mark of: its focused pane's.
    fn tab_agent(&self, tab: &TerminalTab, cx: &App) -> Option<String> {
        let pane = tab.focused_session_id;
        let session = saved_workspace(cx).and_then(|workspace| workspace.session(pane));
        agent_at_prompt(self.panes.read(cx).summary(pane, cx), session).map(str::to_owned)
    }

    /// `spoken_position` says which group's strip it is, where there are several.
    pub(super) fn strip(
        &mut self,
        group: &GroupView,
        spoken_position: Option<String>,
        width: f32,
        width_of: TextWidth,
        now: Instant,
        cx: &mut Context<TabArea>,
    ) -> impl IntoElement + use<> {
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let fit = fit(width, group.tabs.len(), metrics);
        let scroll = self.reveal_shown_tab(group, fit, now, cx);
        let travelled = travelled(&scroll, fit);
        let overflow = Overflow::new(travelled, fit.viewport, fit.layout.content_width(fit.count));
        let strip_ids = group.tab_ids();
        let is_shuffling = self
            .tab_drag
            .as_ref()
            .is_some_and(|drag| drag.is_shuffling(&strip_ids));

        let tabs: Vec<AnyElement> = group
            .tabs
            .iter()
            .map(|tab| {
                let face = TabFace {
                    is_shown: group.shown == Some(tab.id()),
                    is_in_focused_group: group.is_focused,
                    look: self
                        .tab_drag
                        .as_ref()
                        .map_or(TabLook::Resting, |drag| drag.look(tab.id(), is_shuffling)),
                    displacement: self.slides.displacement(tab.id(), now),
                };
                self.tab(tab, &strip_ids, face, fit, theme, metrics, width_of, cx)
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
        let row = div()
            .id(ElementId::NamedChild(
                Arc::new(ElementId::Uuid(group_id.uuid())),
                "tabs".into(),
            ))
            .role(Role::TabList)
            .when_some(spoken_position, |row, position| row.aria_label(position))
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
            .id(ElementId::NamedChild(
                Arc::new(ElementId::Uuid(group_id.uuid())),
                "strip".into(),
            ))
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
                                .on_scroll(cx.listener(move |area, _, _, cx| {
                                    if let Some(strip) = area.strips.get_mut(&group_id) {
                                        strip.glide = None;
                                    }
                                    cx.notify();
                                })),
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
                },
                theme,
                metrics,
                cx,
            ))
            .child(
                div()
                    .id(ElementId::NamedChild(
                        Arc::new(ElementId::Uuid(group_id.uuid())),
                        "strip-end".into(),
                    ))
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
    fn reveal_shown_tab(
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
            self.slides
                .shuffled(&before, &after, fit.layout.tab_width, now);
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

    #[allow(clippy::too_many_arguments)]
    fn tab(
        &self,
        tab: &StripTab,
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
        let is_hovered = self.hovered == Some(id);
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
        let tab_title = match tab {
            StripTab::Terminal(tab) => self.tab_title(tab, cx),
            StripTab::File { title, .. } => title.clone(),
            StripTab::AllChanges { .. } => t!("all-changes-tab-title"),
        };
        let path = match tab {
            StripTab::File { path, .. } => Some(path.clone()),
            StripTab::Terminal(_) | StripTab::AllChanges { .. } => None,
        };
        let is_struck = matches!(tab, StripTab::File { .. })
            && self
                .file_tab(id)
                .is_some_and(|view| view.read(cx).is_file_gone());

        let pending_comments = match tab {
            StripTab::File { path, .. } => pending_count_on(path, self.worktree(), cx),
            StripTab::AllChanges { .. } => pending_count(self.worktree(), cx),
            StripTab::Terminal(_) => 0,
        };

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
            let room = fit.layout.tab_width - metrics.tab_fixed_parts_width() - badge;
            let size = metrics.secondary();
            let width = width_of(&tab_title, TextFace::Interface(weight), size);
            is_title_drawn(width, room, truncated_line_floor(size))
        };
        let title: Option<AnyElement> = match renaming.clone() {
            Some(field) => Some(div().flex_1().min_w_0().child(field).into_any_element()),
            // Its place is kept undrawn, as Swift's hidden title kept its gaps.
            None if !draws_title => Some(div().into_any_element()),
            None => Some(
                div()
                    .debug_selector(|| format!("tab-title {tab_title}"))
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .when(is_struck, |title| title.line_through())
                    .child(middle_cut_text(tab_title.clone()))
                    .into_any_element(),
            ),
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
        let (glyph, spoken) = match terminal.clone() {
            Some(terminal) => {
                let state = self.tab_state(&terminal, cx);
                let agent = self.tab_agent(&terminal, cx);
                let agent_name = agent.as_deref().map(agent_display_name);
                let spoken = terminal_tab(SpokenTab {
                    title: &tab_title,
                    is_shown,
                    is_split: !terminal.root.is_leaf(),
                    state,
                    agent_name: agent_name.as_deref(),
                });
                let ground = GlyphGround { ring, wash };
                let mark = PaneMark::of(agent.as_deref(), is_action_tab(&terminal, cx));
                let glyph = state_glyph(
                    terminal, state, mark, ground, theme, metrics, text_color, cx,
                );
                (glyph, spoken)
            }
            None => {
                let icon = match tab {
                    StripTab::AllChanges { .. } => Icon::PlusMinus,
                    StripTab::File { .. } | StripTab::Terminal(_) => Icon::DocumentText,
                };
                let side = metrics.pane_glyph_size();
                let layout = CornerBadgeLayout::on_glyph(side, theme.state_dot_scale());
                let change = self.file_tab(id).and_then(|view| view.read(cx).change());
                let badge = change.map(|change| {
                    let key = change_color_key(change);
                    div()
                        .size(px(layout.diameter))
                        .rounded_full()
                        .bg(theme.interface_color(key, InterfaceSection::Git))
                        .into_any_element()
                });
                let glyph = with_corner_badge(
                    glyph(icon, side, 1.0, text_color),
                    badge,
                    layout,
                    ring,
                    wash,
                )
                .into_any_element();
                let spoken = match tab {
                    StripTab::File { .. } => file_tab(&tab_title, is_shown, change),
                    StripTab::AllChanges { .. } | StripTab::Terminal(_) => {
                        all_changes_tab(&tab_title, is_shown)
                    }
                };
                (glyph, spoken_with_pending(&spoken, pending_comments))
            }
        };

        div()
            .id(element_id("tab", id))
            .debug_selector(|| format!("tab {tab_title}"))
            .role(Role::Tab)
            .aria_label(spoken)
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
            .when(is_washed(is_shown, is_hovered), |tab| {
                // Short of the strip's bottom hairline, which runs under every tab
                // but the shown one.
                tab.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .bottom(px(HAIRLINE_THICKNESS))
                        .bg(theme
                            .interface_color(InterfaceColorKey::Fill, InterfaceSection::TabBar)),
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
                    .children(title)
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
    #[allow(clippy::too_many_arguments)]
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
            .child(glyph(icon, metrics.body_size(), 1.0, resting))
            .role(Role::Button)
            .aria_label(match end {
                StripEnd::Leading => t!("tab-more-left"),
                StripEnd::Trailing => t!("tab-more-right"),
            })
            .with_tooltip(match end {
                StripEnd::Leading => t!("tab-scroll-left"),
                StripEnd::Trailing => t!("tab-scroll-right"),
            })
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
fn travelled(scroll: &ScrollHandle, fit: StripFit) -> f32 {
    if fit.layout.scrolls {
        -f32::from(scroll.offset().x)
    } else {
        0.0
    }
}

fn fit(width: f32, count: usize, metrics: Metrics) -> StripFit {
    let widths = metrics.tab_strip_widths();
    let available = widths.tabs_available(width);
    let layout = TabStripLayout::new(
        available,
        count,
        metrics.tab_min_width(),
        metrics.tab_max_width(),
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

/// The X on a tab, its room kept while it is hidden so the title never shifts.
fn close_button(
    id: TabId,
    is_visible: bool,
    theme: &Theme,
    section: InterfaceSection,
    metrics: Metrics,
    cx: &mut Context<TabArea>,
) -> impl IntoElement + use<> {
    let side = px(metrics.tab_close_button_side());
    let button = div().id(element_id("close-tab", id)).flex_none().size(side);
    if !is_visible {
        return button;
    }
    let resting = theme.interface_color(InterfaceColorKey::TextSecondary, section);
    let lit = theme.interface_color(InterfaceColorKey::Text, section);
    // The strip's fill, as a terminal tab's section has none.
    let lit_fill = theme.interface_color(InterfaceColorKey::Fill, InterfaceSection::TabBar);
    button
        .group(CLOSE_BUTTON_GROUP)
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
        .hover(|button| button.bg(lit_fill))
        .child(
            svg()
                .path(Icon::Close.path())
                .size(px(metrics.small()))
                .text_color(resting)
                .group_hover(CLOSE_BUTTON_GROUP, |glyph| glyph.text_color(lit)),
        )
        .debug_selector(|| "close-tab".to_owned())
        .role(Role::Button)
        .aria_label(t!("tab-close"))
        .with_tooltip(t!("tab-close"))
        .on_click(cx.listener(move |area, _, window, cx| {
            cx.stop_propagation();
            area.close_tab(id, window, cx);
        }))
}

/// The group a strip's buttons act on, and what they show.
#[derive(Clone, Copy)]
struct StripButtons {
    group: GroupId,
    shown: Option<TabId>,
    shows_splits: bool,
    is_focused_group: bool,
}

impl TabArea {
    /// New Tab and the two splits, outside the scroller so a full strip cannot
    /// push them out of reach. The splits split the group's shown tab.
    fn strip_buttons(
        &self,
        buttons: StripButtons,
        theme: &Theme,
        metrics: Metrics,
        cx: &mut Context<TabArea>,
    ) -> impl IntoElement + use<> {
        let StripButtons {
            group,
            shown,
            shows_splits,
            is_focused_group,
        } = buttons;
        let color = |key| theme.interface_color(key, InterfaceSection::TabBar);
        let resting = color(InterfaceColorKey::TextSecondary);
        let lit = color(InterfaceColorKey::Text);
        let is_menu_open = self.menu == Some(OpenTabMenu::NewTab(group));
        let shortcuts = shortcuts_in_force(cx);
        let new_tab = div()
            .id(ElementId::NamedChild(
                Arc::new(ElementId::Uuid(group.uuid())),
                "new-tab".into(),
            ))
            .debug_selector(move || format!("new-tab {group}"))
            .group(NEW_TAB_BUTTON_GROUP)
            .relative()
            .flex_none()
            .w(px(metrics.new_tab_button_width()))
            .h_full()
            .child(
                hover_square(metrics)
                    .when(is_menu_open, |square| {
                        square.bg(color(InterfaceColorKey::Fill))
                    })
                    .group_hover(NEW_TAB_BUTTON_GROUP, |square| {
                        square.bg(color(InterfaceColorKey::Fill))
                    }),
            )
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(MENU_CHEVRON_GAP + CHEVRON_SIDE_SPACE))
                    .pl(px(metrics.strip_glyph_inset() + PLUS_SIDE_SPACE))
                    .child(hover_glyph(Icon::Plus, metrics.glyph(), resting, lit))
                    .child(hover_glyph(
                        Icon::MenuChevron,
                        metrics.menu_chevron_size(),
                        resting,
                        lit,
                    )),
            )
            .children(self.new_tab_menu(group, cx))
            .role(Role::Button)
            .aria_label(t!("tab-new"))
            .aria_expanded(is_menu_open)
            .when(!is_menu_open, |button| {
                button.with_tooltip(new_tab_help(is_focused_group))
            })
            .on_menu_press(cx.listener(move |area, _, _, cx| {
                area.toggle_menu(OpenTabMenu::NewTab(group), cx);
            }));
        let split = |icon, axis: SplitAxis, name: &'static str, label: String| {
            let is_hovered = self.hovered_split == Some((group, axis));
            // A file or All changes tab in front has no pane to split.
            let is_lit = is_hovered && shown.is_some();
            let tint = match (shown, is_lit) {
                (None, _) => resting.opacity(DISABLED_SPLIT_OPACITY),
                (Some(_), true) => lit,
                (Some(_), false) => resting,
            };
            div()
                .id(ElementId::NamedChild(
                    Arc::new(ElementId::Uuid(group.uuid())),
                    name.into(),
                ))
                .debug_selector(move || format!("{name} {group}"))
                .relative()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .w(px(metrics.split_button_width()))
                .h_full()
                .when(is_lit, |button| {
                    button.child(hover_square(metrics).bg(color(InterfaceColorKey::Fill)))
                })
                .child(glyph(icon, metrics.glyph(), SPLIT_ASPECT_RATIO, tint).relative())
                .role(Role::Button)
                .aria_label(label)
                .with_tooltip(split_help(axis, is_focused_group, &shortcuts))
                .on_hover(cx.listener(move |area, is_hovered: &bool, _, cx| {
                    let button = Some((group, axis));
                    if *is_hovered {
                        area.hovered_split = button;
                    } else if area.hovered_split == button {
                        area.hovered_split = None;
                    }
                    cx.notify();
                }))
                .when_some(shown, |button, tab| {
                    button.on_click(cx.listener(move |area, _, window, cx| {
                        // An alert over the window would hide the pointer leaving.
                        area.hovered_split = None;
                        area.split_tab(tab, axis, cx);
                        area.take_keyboard(window, cx);
                    }))
                })
        };
        div()
            .flex()
            .flex_row()
            .flex_none()
            .h_full()
            .child(new_tab)
            .when(shows_splits, |buttons| {
                buttons
                    .child(split(
                        Icon::SplitRight,
                        SplitAxis::Horizontal,
                        "split-right",
                        t!("tab-split-right"),
                    ))
                    .child(split(
                        Icon::SplitDown,
                        SplitAxis::Vertical,
                        "split-down",
                        t!("tab-split-down"),
                    ))
            })
    }
}

/// The square a strip button lights under the pointer, filled by its caller.
fn hover_square(metrics: Metrics) -> Div {
    let inset = px(metrics.strip_button_hover_inset());
    div()
        .absolute()
        .top(inset)
        .bottom(inset)
        .left(inset)
        .right(inset)
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
}

/// What a tab's glyph sits on, which its badge is ringed in.
struct GlyphGround {
    ring: Hsla,
    wash: Option<Hsla>,
}

/// Whether its focused pane is an action's, as its agent is that pane's.
fn is_action_tab(tab: &TerminalTab, cx: &App) -> bool {
    saved_workspace(cx)
        .and_then(|workspace| workspace.session(tab.focused_session_id))
        .is_some_and(|session| session.action_name.is_some())
}

/// A split tab's own symbol, its panes being more than one, gives way to the
/// mark of an agent in the focused pane.
fn shows_split_symbol(mark: PaneMark<'_>, tab: &TerminalTab) -> bool {
    !matches!(mark, PaneMark::Agent(_)) && !tab.root.is_leaf()
}

/// The focused pane's mark or the split symbol, its state badged on the corner;
/// while there is a state it is a button that clears it.
#[allow(clippy::too_many_arguments)]
fn state_glyph(
    tab: TerminalTab,
    state: Option<SessionState>,
    mark: PaneMark<'_>,
    ground: GlyphGround,
    theme: &Theme,
    metrics: Metrics,
    text_color: Hsla,
    cx: &mut Context<TabArea>,
) -> AnyElement {
    let size = metrics.pane_glyph_size();
    let layout = CornerBadgeLayout::on_glyph(size, theme.state_dot_scale());
    let badge = state.map(|state| {
        let color = theme.interface_color(dot_color_key(state), InterfaceSection::States);
        state_dot(dot_kind(state), color, layout.diameter)
    });
    let mark = if shows_split_symbol(mark, &tab) {
        glyph(Icon::SplitRight, size, SPLIT_ASPECT_RATIO, text_color).into_any_element()
    } else {
        pane_mark(mark, size, text_color, theme)
    };
    let badged = with_corner_badge(mark, badge, layout, ground.ring, ground.wash);
    if state.is_none() {
        return badged.into_any_element();
    }
    let reach = clear_target_reach(layout);
    div()
        .id(element_id("tab-state", tab.id))
        .debug_selector(|| "tab-state".to_owned())
        .flex_none()
        .pt(px(reach.top))
        .pl(px(reach.left))
        .pb(px(reach.bottom))
        .pr(px(reach.right))
        .mt(px(-reach.top))
        .ml(px(-reach.left))
        .mb(px(-reach.bottom))
        .mr(px(-reach.right))
        .child(badged)
        .role(Role::Button)
        .aria_label(t!("tab-state-clear-status", state = state_name(state)))
        .with_tooltip(t!("tab-state-click-to-clear", state = state_name(state)))
        .on_click(cx.listener(move |area, _, _, cx| {
            cx.stop_propagation();
            area.clear_state(&tab, cx);
        }))
        .into_any_element()
}

/// A glyph `size` tall, `aspect_ratio` times as wide.
fn glyph(icon: Icon, size: f32, aspect_ratio: f32, color: Hsla) -> Svg {
    svg()
        .path(icon.path())
        .flex_none()
        .w(px(size * aspect_ratio))
        .h(px(size))
        .text_color(color)
}

/// A New Tab glyph, lit with the button under the pointer.
fn hover_glyph(icon: Icon, size: f32, resting: Hsla, lit: Hsla) -> impl IntoElement {
    svg()
        .path(icon.path())
        .flex_none()
        .size(px(size))
        .text_color(resting)
        .group_hover(NEW_TAB_BUTTON_GROUP, |glyph| glyph.text_color(lit))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use multishell_core::model::settings::{KeyCombination, ShortcutOverride, ShortcutPlatform};
    use multishell_core::model::worktree::Worktree;
    use multishell_core::store::{StateFile, WorkspaceStore};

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
    fn only_the_focused_groups_split_buttons_name_their_keys() {
        let mac = ShortcutOverrides::on(ShortcutPlatform::Mac);
        let linux = ShortcutOverrides::on(ShortcutPlatform::Linux);
        assert_eq!(
            split_help(SplitAxis::Horizontal, true, &mac),
            "Split Right (⌘D)"
        );
        assert_eq!(
            split_help(SplitAxis::Vertical, true, &linux),
            "Split Down (Ctrl+Alt+D)"
        );
        assert_eq!(
            split_help(SplitAxis::Vertical, false, &mac),
            "Split Down in This Group"
        );
    }

    #[test]
    fn a_split_button_names_the_keys_chosen_for_it_and_none_once_they_are_removed() {
        let mut shortcuts = ShortcutOverrides::on(ShortcutPlatform::Mac);
        let chosen = KeyCombination::from_spelling("cmd+backslash").unwrap();
        for (change, help) in [
            (ShortcutOverride::Keys(chosen), "Split Right (⌘\\)"),
            (ShortcutOverride::NoKeys, "Split Right"),
        ] {
            shortcuts.set(Some(change), ShortcutCommand::SplitRight);
            assert_eq!(split_help(SplitAxis::Horizontal, true, &shortcuts), help);
        }
    }

    #[test]
    fn only_another_groups_new_tab_button_says_which_group_it_opens_in() {
        assert_eq!(new_tab_help(true), "New Tab");
        assert_eq!(new_tab_help(false), "New Tab in This Group");
    }

    #[test]
    fn only_a_tab_behind_the_shown_one_washes_under_the_pointer() {
        assert!(is_washed(false, true));
        assert!(!is_washed(true, true));
        assert!(!is_washed(false, false));
    }

    #[test]
    fn a_split_tab_has_its_own_symbol_only_with_no_agent_in_its_focused_pane() {
        let folder = tempfile::tempdir().unwrap();
        let state = folder.path().join("state.json");
        let (mut store, _) = WorkspaceStore::restored_from(StateFile::new(state));
        let project = Path::new("/repos/demo");
        store.add_project(project, None);
        let main = Worktree::new(project, project.to_path_buf(), "main".to_owned());
        store.replace_worktrees(vec![main], project, &Default::default());
        let whole = store.open_tab(project, None, None).unwrap();
        store.split_focused_pane(whole.id, SplitAxis::Horizontal);
        let split = store.workspace().tab(whole.id).unwrap();

        assert!(!shows_split_symbol(PaneMark::Shell, &whole));
        assert!(!shows_split_symbol(PaneMark::Action, &whole));
        assert!(shows_split_symbol(PaneMark::Shell, split));
        assert!(shows_split_symbol(PaneMark::Action, split));
        assert!(!shows_split_symbol(PaneMark::Agent("claude"), split));
    }
}
