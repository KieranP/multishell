//! One tab of a strip: its fill, its mark, its title and its X.
//! See docs/design/tabs-and-groups/tab-strip.md.

use gpui::{
    ClickEvent, Context, FontWeight, IntoElement, MouseButton, MouseDownEvent, Role, SharedString,
    div, prelude::*, px,
};
use multishell_core::model::tabs::TabId;
use multishell_ui::components::empty_drag_preview::EmptyDragPreview;
use multishell_ui::components::glyph_button::{
    GlyphButtonColors, GlyphButtonSize, sized_glyph_button,
};
use multishell_ui::components::middle_cut_text::middle_cut_text;
use multishell_ui::components::screen_reader::undrawn_button;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::fonts::MEDIUM_WEIGHT;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{HAIRLINE_THICKNESS, Metrics};
use multishell_ui::text_width::{TextFace, TextWidth, truncated_line_floor};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::drawn_group::StripTab;
use super::strip_content::TabContent;
use super::strip_layout::StripFit;
use super::strip_metrics::{
    TAB_ITEM_GAP, TAB_SIDE_INSET, tab_close_button_side, tab_fixed_parts_width,
};
use super::tab_area::TabArea;
use super::tab_drag::{DraggedTab, TabLook};
use super::tab_glyph::{TabGlyphColors, tab_glyph};
use super::tab_menus::OpenTabMenu;
use super::tab_strip::element_id;
use crate::agent_launch::agent_display_name;
use crate::review_comments::count_badge::{
    review_count_badge, review_count_badge_width, spoken_with_pending,
};
use crate::spoken::{SpokenTab, all_changes_tab, file_tab, terminal_tab};
use crate::words::t;

/// What one tab is drawn from, besides the tab.
#[derive(Clone, Copy)]
pub(super) struct TabFace {
    pub(super) is_shown: bool,
    pub(super) is_in_focused_group: bool,
    pub(super) look: TabLook,
    /// How far right of its place it is drawn.
    pub(super) displacement: f32,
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

impl TabArea {
    #[expect(
        clippy::too_many_arguments,
        reason = "the strip works out what its tabs share"
    )]
    pub(super) fn tab(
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
