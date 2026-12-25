//! New Tab and the two splits at the end of each strip.

use gpui::{Context, Div, Hsla, IntoElement, Role, div, prelude::*, px, svg};
use multishell_core::model::settings::{ShortcutCommand, ShortcutOverrides};
use multishell_core::model::tabs::{GroupId, TabId};
use multishell_core::shared::layout::SplitAxis;
use multishell_ui::components::keyboard_control::KeyboardControl;
use multishell_ui::components::tooltip::WithTooltip;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::{DISABLED_OPACITY, GLYPH_BUTTON_CORNER_RADIUS, Metrics};
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::strip_metrics::{
    MENU_CHEVRON_GAP, menu_chevron_size, new_tab_button_width, split_button_width,
    strip_button_hover_inset, strip_glyph_inset,
};
use super::tab_area::TabArea;
use super::tab_glyph::glyph;
use super::tab_menus::OpenTabMenu;
use super::tab_strip::element_id;
use crate::menus::keys_in_parentheses;
use crate::words::t;

/// Clear space SF Symbols leaves beside the New Tab plus and its chevron.
const PLUS_SIDE_SPACE: f32 = 1.0;
const CHEVRON_SIDE_SPACE: f32 = 1.0;
const NEW_TAB_BUTTON_GROUP: &str = "new-tab-button";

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

/// The group a strip's buttons act on, and what they show.
#[derive(Clone, Copy)]
pub(super) struct StripButtons {
    pub(super) group: GroupId,
    pub(super) shown: Option<TabId>,
    pub(super) shows_splits: bool,
    pub(super) is_focused_group: bool,
    pub(super) hovered_split: Option<SplitAxis>,
}

impl TabArea {
    /// New Tab and the two splits, outside the scroller so a full strip cannot
    /// push them out of reach. The splits split the group's shown tab.
    pub(super) fn strip_buttons(
        &self,
        buttons: StripButtons,
        shortcuts: &ShortcutOverrides,
        theme: &Theme,
        metrics: Metrics,
        cx: &mut Context<TabArea>,
    ) -> impl IntoElement + use<> {
        let StripButtons {
            group,
            shown,
            shows_splits,
            is_focused_group,
            hovered_split,
        } = buttons;
        let color = |key| theme.interface_color(key, InterfaceSection::TabBar);
        let resting = color(InterfaceColorKey::TextSecondary);
        let lit = color(InterfaceColorKey::Text);
        let is_menu_open = self.menu == Some(OpenTabMenu::NewTab(group));
        let new_tab = div()
            .id(element_id("new-tab", group.uuid()))
            .debug_selector(move || format!("new-tab {group}"))
            .group(NEW_TAB_BUTTON_GROUP)
            .relative()
            .flex_none()
            .w(px(new_tab_button_width(metrics)))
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
                    .pl(px(strip_glyph_inset(metrics) + PLUS_SIDE_SPACE))
                    .child(hover_glyph(Icon::Plus, metrics.glyph(), resting, lit))
                    .child(hover_glyph(
                        Icon::MenuChevron,
                        menu_chevron_size(metrics),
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
            .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
            .on_menu_press_or_key(cx.listener(move |area, _, _, cx| {
                area.toggle_menu(OpenTabMenu::NewTab(group), cx);
            }));
        let split = |icon, axis: SplitAxis, name: &'static str, label: String| {
            let is_hovered = hovered_split == Some(axis);
            // A file or All changes tab in front has no pane to split.
            let is_lit = is_hovered && shown.is_some();
            let tint = match (shown, is_lit) {
                (None, _) => resting.opacity(DISABLED_OPACITY),
                (Some(_), true) => lit,
                (Some(_), false) => resting,
            };
            div()
                .id(element_id(name, group.uuid()))
                .debug_selector(move || format!("{name} {group}"))
                .relative()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .w(px(split_button_width(metrics)))
                .h_full()
                .when(is_lit, |button| {
                    button.child(hover_square(metrics).bg(color(InterfaceColorKey::Fill)))
                })
                .child(glyph(icon, metrics.glyph(), tint).relative())
                .role(Role::Button)
                .aria_label(label)
                .with_tooltip(split_help(axis, is_focused_group, shortcuts))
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
                    button
                        .reached_by_tab_alone(GLYPH_BUTTON_CORNER_RADIUS)
                        .on_click(cx.listener(move |area, _, window, cx| {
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
    let inset = px(strip_button_hover_inset(metrics));
    div()
        .absolute()
        .top(inset)
        .bottom(inset)
        .left(inset)
        .right(inset)
        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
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
    use multishell_core::model::settings::{KeyCombination, ShortcutOverride, ShortcutPlatform};

    use super::*;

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
}
