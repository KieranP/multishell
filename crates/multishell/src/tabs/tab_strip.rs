//! The strip over a worktree's tab area: its tabs, arrows when they overflow,
//! and New Tab and the splits. See Docs/design/tabs-and-groups/tab-strip.md.

use gpui::{
    AnyElement, ClickEvent, Context, DragMoveEvent, ElementId, FontWeight, Hsla, IntoElement,
    Render, SharedString, Window, div, point, prelude::*, px, svg,
};

use multishell_daemon::SessionState;

use super::strip_layout::{Overflow, StripEnd, TabStripLayout};
use super::tab_area::TabArea;
use super::tab_state::{clear_target_reach, dot_color_key, dot_kind};
use super::worktree_tabs::{Tab, TabId};
use crate::appearance::Appearance;
use crate::components::corner_badge::{CornerBadgeLayout, with_corner_badge};
use crate::components::state_dot::state_dot;
use crate::icons::{Icon, SPLIT_ASPECT_RATIO, TERMINAL_ASPECT_RATIO};
use crate::metrics::{
    GLYPH_BUTTON_CORNER_RADIUS, HAIRLINE_THICKNESS, MENU_CHEVRON_GAP, Metrics, TAB_ITEM_GAP,
    TAB_SIDE_INSET,
};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

/// How a tab dragged along its own strip is drawn, so it reads as in the air.
const SHUFFLING_OPACITY: f32 = 0.55;
const NEW_TAB_BUTTON_GROUP: &str = "new-tab-button";
const CLOSE_BUTTON_GROUP: &str = "close-tab-button";

/// What a tab drag carries.
#[derive(Clone, Copy)]
struct DraggedTab(TabId);

/// Nothing follows the pointer: the tab itself moves along the strip.
struct DragPreview;

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<DragPreview>) -> impl IntoElement {
        div()
    }
}

/// Every group's shown tab draws its X, and any tab under the pointer.
fn shows_close_button(is_shown: bool, is_hovered: bool) -> bool {
    is_shown || is_hovered
}

/// A tab behind the shown one lights under the pointer; the shown tab is
/// already filled.
fn is_washed(is_shown: bool, is_hovered: bool) -> bool {
    is_hovered && !is_shown
}

fn element_id(part: &'static str, tab: TabId) -> ElementId {
    (part, tab.number()).into()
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

impl TabArea {
    pub(super) fn strip(&mut self, cx: &mut Context<TabArea>) -> impl IntoElement + use<> {
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let fit = self.fit(metrics);
        self.reveal_shown_tab(fit);
        let travelled = self.travelled(fit);
        let overflow = Overflow::new(travelled, fit.viewport, fit.layout.content_width(fit.count));

        let tabs: Vec<AnyElement> = self
            .tabs()
            .tabs()
            .iter()
            .map(|tab| self.tab(tab, fit, theme, metrics, cx).into_any_element())
            .collect();
        let row = div()
            .id("tab-strip-tabs")
            .flex()
            .flex_row()
            .h_full()
            .children(tabs)
            .on_drag_move(
                cx.listener(move |area, event: &DragMoveEvent<DraggedTab>, _, cx| {
                    area.drag_moved(event, fit, cx);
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

        div()
            .id("tab-strip")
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
                        .child(self.arrow(StripEnd::Leading, overflow, fit, theme, metrics, cx))
                        .child(
                            row.w(px(fit.viewport))
                                .flex_none()
                                .overflow_x_scroll()
                                .track_scroll(&self.strip_scroll)
                                .on_scroll(cx.listener(|_, _, _, cx| cx.notify())),
                        )
                        .child(self.arrow(StripEnd::Trailing, overflow, fit, theme, metrics, cx))
                } else {
                    strip.child(row.flex_none())
                }
            })
            .child(strip_buttons(fit.shows_splits, theme, metrics, cx))
            .child(hairline().top_0())
            .on_drop(cx.listener(|area, _: &DraggedTab, _, cx| area.end_drag(cx)))
    }

    /// How far the tabs have scrolled. A strip that fits does not track its
    /// scroller, which keeps whatever offset it had when the strip last scrolled.
    fn travelled(&self, fit: StripFit) -> f32 {
        if fit.layout.scrolls {
            -f32::from(self.strip_scroll.offset().x)
        } else {
            0.0
        }
    }

    fn fit(&self, metrics: Metrics) -> StripFit {
        let widths = metrics.tab_strip_widths();
        let width = self.width();
        let available = widths.tabs_available(width);
        let count = self.tabs().tabs().len();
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

    /// A tab newly shown, from the keyboard or just opened, is scrolled to the
    /// middle of a strip too full to show it.
    fn reveal_shown_tab(&mut self, fit: StripFit) {
        let shown = self.tabs().shown();
        if self.revealed == shown {
            return;
        }
        self.revealed = shown;
        if !fit.layout.scrolls {
            return;
        }
        if let Some(index) = shown.and_then(|id| self.tabs().index_of(id)) {
            let offset = fit.layout.offset_centring(index, fit.viewport, fit.count);
            self.strip_scroll.set_offset(point(px(-offset), px(0.0)));
        }
    }

    fn drag_moved(
        &mut self,
        event: &DragMoveEvent<DraggedTab>,
        fit: StripFit,
        cx: &mut Context<TabArea>,
    ) {
        let position = event.event.position;
        if !event.bounds.contains(&position) {
            return;
        }
        let DraggedTab(dragged) = *event.drag(cx);
        let travelled = self.travelled(fit);
        let x = f32::from(position.x - event.bounds.left()) + travelled;
        let Some((index, placement)) = fit.layout.drop_target(x, fit.count) else {
            return;
        };
        let anchor = self.tabs().tabs()[index].id();
        self.shuffle(dragged, placement, anchor, cx);
    }

    fn tab(
        &self,
        tab: &Tab,
        fit: StripFit,
        theme: &Theme,
        metrics: Metrics,
        cx: &mut Context<TabArea>,
    ) -> impl IntoElement + use<> {
        let id = tab.id();
        let is_shown = self.tabs().shown() == Some(id);
        let is_hovered = self.hovered == Some(id);
        let is_dragged = self.drag.as_ref().is_some_and(|drag| drag.tab == id);
        let section = if is_shown {
            InterfaceSection::TerminalTab
        } else {
            InterfaceSection::TabBar
        };
        let color = |key| theme.interface_color(key, section);
        // With one group, the shown tab is always in the group the keyboard is in.
        let text_color = if is_shown {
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

        let title: AnyElement = match renaming.clone() {
            Some(field) => div().flex_1().min_w_0().child(field).into_any_element(),
            None => div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis_middle()
                .child(SharedString::from(self.shown_title(tab, cx)))
                .into_any_element(),
        };

        div()
            .id(element_id("tab", id))
            .relative()
            .flex_none()
            .w(px(fit.layout.tab_width))
            .h_full()
            .overflow_hidden()
            .when(is_dragged, |tab| tab.opacity(SHUFFLING_OPACITY))
            .when(is_shown, |tab| {
                tab.bg(theme
                    .interface_color(InterfaceColorKey::Background, InterfaceSection::TerminalTab))
                    .child(side().left_0())
                    .child(side().right_0())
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
                    .when(is_shown, |face| face.font_weight(FontWeight::MEDIUM))
                    .text_color(text_color)
                    .child(state_glyph(
                        id,
                        self.summary(id, cx).and_then(|summary| summary.state),
                        GlyphGround {
                            ring: color(InterfaceColorKey::Background),
                            wash: is_washed(is_shown, is_hovered).then(|| {
                                theme.interface_color(
                                    InterfaceColorKey::Fill,
                                    InterfaceSection::TabBar,
                                )
                            }),
                        },
                        theme,
                        metrics,
                        text_color,
                        cx,
                    ))
                    .child(title)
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
            // While renaming, a click or drag in the field places the caret or
            // selects; showing the tab would take the keyboard and commit.
            .when(renaming.is_none(), |tab| {
                tab.on_click(cx.listener(move |area, event: &ClickEvent, window, cx| {
                    if event.click_count() == 2 {
                        area.begin_renaming(id, window, cx);
                    } else {
                        area.show_tab(id, window, cx);
                    }
                }))
                .on_drag(DraggedTab(id), |_, _, _, cx| cx.new(|_| DragPreview))
            })
    }

    /// One end's arrow, drawn only where there are tabs past it. Its room is
    /// kept either way, so the tabs stay put as an end runs out.
    fn arrow(
        &self,
        end: StripEnd,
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
            .flex()
            .items_center()
            .justify_center()
            .child(glyph(icon, metrics.body_size(), 1.0, resting))
            .on_click(cx.listener(move |area, _, _, cx| area.step(end, fit, cx)))
    }

    /// Scrolls by the tab that end clips, else the next one past it.
    fn step(&mut self, end: StripEnd, fit: StripFit, cx: &mut Context<TabArea>) {
        let travelled = self.travelled(fit);
        let Some(index) = fit
            .layout
            .step_target(end, travelled, fit.viewport, fit.count)
        else {
            return;
        };
        let offset = fit
            .layout
            .offset_revealing(index, end, fit.viewport, fit.count);
        self.strip_scroll.set_offset(point(px(-offset), px(0.0)));
        cx.notify();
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
        .on_click(cx.listener(move |area, _, window, cx| {
            cx.stop_propagation();
            area.close_tab(id, window, cx);
        }))
}

/// New Tab and the two splits, outside the scroller so a full strip cannot
/// push them out of reach. The splits draw but do nothing until splits land.
fn strip_buttons(
    shows_splits: bool,
    theme: &Theme,
    metrics: Metrics,
    cx: &mut Context<TabArea>,
) -> impl IntoElement + use<> {
    let color = |key| theme.interface_color(key, InterfaceSection::TabBar);
    let resting = color(InterfaceColorKey::TextSecondary);
    let lit = color(InterfaceColorKey::Text);
    let inset = px(metrics.strip_button_hover_inset());
    let new_tab = div()
        .id("new-tab")
        .group(NEW_TAB_BUTTON_GROUP)
        .relative()
        .flex_none()
        .w(px(metrics.new_tab_button_width()))
        .h_full()
        .child(
            div()
                .absolute()
                .top(inset)
                .bottom(inset)
                .left(inset)
                .right(inset)
                .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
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
                .gap(px(MENU_CHEVRON_GAP))
                .pl(px(metrics.strip_glyph_inset()))
                .child(hover_glyph(Icon::Plus, metrics.glyph(), resting, lit))
                .child(hover_glyph(
                    Icon::MenuChevron,
                    metrics.menu_chevron_size(),
                    resting,
                    lit,
                )),
        )
        .on_click(cx.listener(|area, _, window, cx| area.open_tab(window, cx)));
    let split = |icon| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .w(px(metrics.split_button_width()))
            .h_full()
            .child(glyph(icon, metrics.glyph(), SPLIT_ASPECT_RATIO, resting))
    };
    div()
        .flex()
        .flex_row()
        .flex_none()
        .h_full()
        .child(new_tab)
        .when(shows_splits, |buttons| {
            buttons
                .child(split(Icon::SplitRight))
                .child(split(Icon::SplitDown))
        })
}

/// What a tab's glyph sits on, which its badge is ringed in.
struct GlyphGround {
    ring: Hsla,
    wash: Option<Hsla>,
}

/// The tab's terminal glyph, its state badged on the corner. While there is a
/// state the glyph is a button that clears it.
fn state_glyph(
    id: TabId,
    state: Option<SessionState>,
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
    let badged = with_corner_badge(
        glyph(Icon::Terminal, size, TERMINAL_ASPECT_RATIO, text_color),
        badge,
        layout,
        ground.ring,
        ground.wash,
    );
    if state.is_none() {
        return badged.into_any_element();
    }
    let reach = clear_target_reach(layout);
    div()
        .id(element_id("tab-state", id))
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
        .on_click(cx.listener(move |area, _, _, cx| {
            cx.stop_propagation();
            area.clear_state(id, cx);
        }))
        .into_any_element()
}

/// A glyph `size` tall, `aspect_ratio` times as wide.
fn glyph(icon: Icon, size: f32, aspect_ratio: f32, color: Hsla) -> impl IntoElement {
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
    use super::*;

    #[test]
    fn the_shown_tab_always_draws_its_close_button_and_others_only_under_the_pointer() {
        assert!(shows_close_button(true, false));
        assert!(shows_close_button(true, true));
        assert!(shows_close_button(false, true));
        assert!(!shows_close_button(false, false));
    }

    #[test]
    fn only_a_tab_behind_the_shown_one_washes_under_the_pointer() {
        assert!(is_washed(false, true));
        assert!(!is_washed(true, true));
        assert!(!is_washed(false, false));
    }
}
