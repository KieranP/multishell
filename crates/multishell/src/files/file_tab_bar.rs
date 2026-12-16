//! A file tab's bar: the file's folder and name, its counts, the step buttons,
//! then the switches where they fit and the menus.

use std::sync::Arc;

use gpui::{AnyElement, Context, FontWeight, IntoElement, Window, div, prelude::*, px};
use multishell_core::shared::cycle_direction::CycleDirection;

use super::bar_menu::{MENU_BUTTON_SIDE, menu_button};
use super::diff_rows::{FileRows, LineCounts};
use super::file_tab::{FileTab, Shown};
use super::file_tab_menus::{FileTabMenu, OfferedSwitches};
use super::file_tab_view::{
    BAR_HEIGHT, BAR_LEADING, BAR_SPACING, BAR_TRAILING, COUNTS_GAP, LAYOUT_SWITCH_WIDTH,
    SCOPE_SWITCH_WIDTH, STEP_BUTTON_WIDTH, bar_switch_colors, count_parts, file_name, folder_crumb,
    layout_switch, line_counts, offers_change_scope, scope_switch, step_button,
};
use crate::appearance::Appearance;
use crate::components::screen_reader::ScreenReaderText;
use crate::icons::Icon;
use crate::metrics::{GLYPH_BUTTON_CORNER_RADIUS, HAIRLINE_THICKNESS, Metrics};
use crate::path_fit::{PathFit, path_fit, truncated_path_floor};
use crate::text_width::{TextFace, TextWidth, line_width_in};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};
use crate::words::t;

/// Kept clear between what the bar says and its buttons.
const SPACER_WIDTH: f32 = 8.0;

/// What the bar has to show, before its width decides where the switches go.
pub(super) struct BarContent {
    folder: Option<String>,
    name: String,
    counts: LineCounts,
    has_mode_change: bool,
    pub(super) offered: OfferedSwitches,
}

impl BarContent {
    fn has_counts(&self) -> bool {
        !self.counts.is_empty()
    }

    fn widths(&self, metrics: Metrics, width_of: TextWidth) -> BarWidths {
        let text = |text: &str, weight: FontWeight, size: f32| {
            width_of(text, TextFace::Interface(weight), size).ceil()
        };
        let (added, removed) = count_parts(self.counts);
        let counts: Vec<f32> = [added, removed]
            .into_iter()
            .flatten()
            .map(|count| text(&count, FontWeight::NORMAL, metrics.caption()))
            .collect();
        let mut kept = vec![text(&self.name, FontWeight::SEMIBOLD, metrics.secondary())];
        if self.has_counts() {
            kept.push(counts.iter().sum::<f32>() + COUNTS_GAP * (counts.len() - 1) as f32);
            kept.push(2.0 * STEP_BUTTON_WIDTH);
        }
        if self.has_mode_change {
            kept.push(text(
                &t!("file-mode-changed"),
                FontWeight::NORMAL,
                metrics.secondary(),
            ));
        }
        kept.extend([SPACER_WIDTH, MENU_BUTTON_SIDE]);
        let switches = [
            (self.offered.change_scope, SCOPE_SWITCH_WIDTH),
            (self.offered.layout, LAYOUT_SWITCH_WIDTH),
        ];
        BarWidths {
            kept,
            switches: switches
                .into_iter()
                .filter_map(|(is_offered, width)| is_offered.then_some(width))
                .collect(),
            folder: self
                .folder
                .as_deref()
                .map(|folder| text(folder, FontWeight::NORMAL, metrics.secondary()) + BAR_SPACING),
        }
    }

    pub(super) fn fit(&self, width: f32, metrics: Metrics, width_of: TextWidth) -> BarFit {
        bar_fit(
            width,
            &self.widths(metrics, width_of),
            truncated_path_floor(metrics.secondary()),
        )
    }
}

/// What the bar's parts measure: what never gives way, the switches offered,
/// and the folder with its gap to the name.
#[derive(Clone, Debug, PartialEq)]
struct BarWidths {
    kept: Vec<f32>,
    switches: Vec<f32>,
    folder: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct BarFit {
    pub(super) moves_switches_to_menu: bool,
    folder: PathFit,
}

/// The switches stay on the bar where they fit beside the name, else one menu
/// button takes their place; the folder takes the room left and moves nothing.
fn bar_fit(width: f32, widths: &BarWidths, folder_floor: f32) -> BarFit {
    let spaced = |parts: &[f32]| -> f32 { parts.iter().map(|part| part + BAR_SPACING).sum() };
    let kept = BAR_LEADING + BAR_TRAILING - BAR_SPACING + spaced(&widths.kept);
    let with_switches = kept + spaced(&widths.switches);
    let moves_switches_to_menu = !widths.switches.is_empty() && with_switches > width;
    let taken = if moves_switches_to_menu {
        kept + spaced(&[MENU_BUTTON_SIDE])
    } else {
        with_switches
    };
    BarFit {
        moves_switches_to_menu,
        folder: widths.folder.map_or(PathFit::Hidden, |folder| {
            path_fit(width - taken, folder, folder_floor)
        }),
    }
}

impl FileTab {
    /// The width of the group the tab is drawn in, given before each render.
    pub(crate) fn set_width(&mut self, width: f32) {
        self.width = width;
    }

    fn rows(&self) -> Option<&Arc<FileRows>> {
        match &self.shown {
            Shown::Text(rows) => Some(rows),
            _ => None,
        }
    }

    pub(super) fn bar_content(&self, cx: &Context<FileTab>) -> BarContent {
        let rows = self.rows();
        BarContent {
            folder: folder_crumb(&self.path),
            name: file_name(&self.path).to_owned(),
            counts: rows.map(|rows| rows.counts).unwrap_or_default(),
            has_mode_change: rows.is_some_and(|rows| rows.has_mode_change),
            offered: OfferedSwitches {
                change_scope: offers_change_scope(&self.worktree, cx),
                layout: rows.is_some_and(|rows| rows.offers_split()),
            },
        }
    }

    pub(super) fn bar_fit(
        &self,
        content: &BarContent,
        window: &Window,
        cx: &Context<FileTab>,
    ) -> BarFit {
        let appearance = cx.global::<Appearance>();
        let width_of = line_width_in(window, appearance.ui_font_family.clone());
        content.fit(self.width, appearance.metrics, &width_of)
    }

    pub(super) fn bar(
        &self,
        content: BarContent,
        fit: BarFit,
        cx: &mut Context<FileTab>,
    ) -> impl IntoElement + use<> {
        let appearance = cx.global::<Appearance>();
        let (theme, metrics) = (appearance.theme, appearance.metrics);
        let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
        let (can_go_up, can_go_down) = self.step_ends(cx);
        let switch_colors = bar_switch_colors(theme);
        let has_counts = content.has_counts();
        let folder = content.folder.zip(fit.folder.path_box());
        let location = div()
            .id("file-tab-path")
            .reads_as(self.path.clone())
            .flex()
            .flex_row()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .children(folder.map(|(folder, shown)| {
                shown
                    .pr(px(BAR_SPACING))
                    .text_color(color(InterfaceColorKey::TextTertiary))
                    .child(folder)
            }))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(InterfaceColorKey::Text))
                    .when(self.is_file_gone, |name| name.line_through())
                    .child(content.name),
            );
        div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(px(BAR_SPACING))
            .w_full()
            .h(px(BAR_HEIGHT))
            .pl(px(BAR_LEADING))
            .pr(px(BAR_TRAILING))
            .overflow_hidden()
            .text_size(px(metrics.secondary()))
            .bg(color(InterfaceColorKey::Background))
            .border_b(px(HAIRLINE_THICKNESS))
            .border_color(color(InterfaceColorKey::Border))
            .child(location)
            .when(has_counts, |bar| {
                bar.child(line_counts(content.counts, theme, metrics))
            })
            .when(content.has_mode_change, |bar| {
                bar.child(
                    div()
                        .id("mode-change")
                        .reads_as(t!("file-mode-changed"))
                        .flex_none()
                        .whitespace_nowrap()
                        .text_color(color(InterfaceColorKey::TextTertiary))
                        .child(t!("file-mode-changed")),
                )
            })
            .child(div().flex_1().min_w(px(SPACER_WIDTH)))
            .when(has_counts, |bar| {
                bar.child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_row()
                        .rounded(px(GLYPH_BUTTON_CORNER_RADIUS))
                        .bg(switch_colors.background)
                        .child(self.step_button(CycleDirection::Previous, can_go_up, theme, cx))
                        .child(self.step_button(CycleDirection::Next, can_go_down, theme, cx)),
                )
            })
            .map(|bar| match fit.moves_switches_to_menu {
                true => bar.child(self.menu_button(FileTabMenu::ViewOptions, theme, cx)),
                false => bar
                    .when(content.offered.change_scope, |bar| {
                        bar.child(scope_switch(switch_colors, metrics, cx))
                    })
                    .when(content.offered.layout, |bar| {
                        bar.child(layout_switch(switch_colors, metrics, cx))
                    }),
            })
            .child(self.menu_button(FileTabMenu::Actions, theme, cx))
    }

    fn menu_button(&self, menu: FileTabMenu, theme: &Theme, cx: &Context<FileTab>) -> AnyElement {
        let (id, icon, label) = match menu {
            FileTabMenu::Actions => ("file-actions", Icon::EllipsisCircle, t!("file-actions")),
            FileTabMenu::ViewOptions => {
                ("file-view-options", Icon::Sliders, t!("file-view-options"))
            }
        };
        let is_open = self.bar_menu == Some(menu);
        let toggle = cx.listener(move |view, _: &(), _, cx| view.toggle_bar_menu(menu, cx));
        menu_button(id, icon, label, is_open, theme, toggle)
    }

    fn step_button(
        &self,
        direction: CycleDirection,
        is_enabled: bool,
        theme: &Theme,
        cx: &mut Context<FileTab>,
    ) -> impl IntoElement + use<> {
        let entity = cx.entity();
        step_button(direction, is_enabled, theme, move |_, cx| {
            entity.update(cx, |view, cx| view.step_change(direction, cx));
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLOOR: f32 = 96.0;

    fn widths(switches: &[f32], folder: Option<f32>) -> BarWidths {
        BarWidths {
            kept: vec![80.0, 50.0, SPACER_WIDTH, MENU_BUTTON_SIDE],
            switches: switches.to_vec(),
            folder,
        }
    }

    const KEPT: f32 = BAR_LEADING + 80.0 + 50.0 + 8.0 + 20.0 + 3.0 * BAR_SPACING + BAR_TRAILING;
    const BOTH_SWITCHES: f32 = 150.0 + 130.0 + 2.0 * BAR_SPACING;

    #[test]
    fn the_switches_stay_on_the_bar_to_the_last_point_they_fit_then_move_to_the_menu_together() {
        let widths = widths(&[150.0, 130.0], None);

        assert!(!bar_fit(KEPT + BOTH_SWITCHES, &widths, FLOOR).moves_switches_to_menu);
        assert!(bar_fit(KEPT + BOTH_SWITCHES - 1.0, &widths, FLOOR).moves_switches_to_menu);
    }

    #[test]
    fn a_deep_folder_gives_way_rather_than_moving_the_switches_to_the_menu() {
        let widths = widths(&[150.0, 130.0], Some(2_000.0));
        let full = KEPT + BOTH_SWITCHES;

        assert_eq!(
            bar_fit(full + 200.0, &widths, FLOOR),
            BarFit {
                moves_switches_to_menu: false,
                folder: PathFit::Truncated(200.0)
            }
        );
        assert_eq!(
            bar_fit(full + FLOOR - 1.0, &widths, FLOOR),
            BarFit {
                moves_switches_to_menu: false,
                folder: PathFit::Hidden
            }
        );
    }

    #[test]
    fn the_folder_takes_the_room_the_switches_left_less_their_menu_button() {
        let widths = widths(&[150.0, 130.0], Some(100.0));
        let with_button = KEPT + BAR_SPACING + MENU_BUTTON_SIDE;

        assert_eq!(
            bar_fit(with_button + 100.0, &widths, FLOOR).folder,
            PathFit::Whole
        );
        assert_eq!(
            bar_fit(with_button + 99.0, &widths, FLOOR).folder,
            PathFit::Truncated(99.0)
        );
    }

    #[test]
    fn a_bar_offering_no_switch_never_has_their_menu_button_nor_keeps_it_room() {
        let widths = widths(&[], Some(100.0));

        assert!(!bar_fit(KEPT - 1.0, &widths, FLOOR).moves_switches_to_menu);
        assert_eq!(bar_fit(KEPT + 100.0, &widths, FLOOR).folder, PathFit::Whole);
    }
}
