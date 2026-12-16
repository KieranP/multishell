//! The grid of glyphs a project's icon is picked from, popped up under its
//! field: groups under pinned headers, a bar that jumps to one, and the arrows.

mod layout;

use std::sync::LazyLock;

use gpui::{
    AnyElement, Axis, Context, FocusHandle, FontWeight, KeyDownEvent, Role, ScrollHandle, Stateful,
    Window, div, point, prelude::*, px, svg,
};
use multishell_core::model::project::ProjectId;

use self::layout::{CELL_SIDE, CONTENT_WIDTH, HEADER_HEIGHT, PaletteLayout, Step};
use super::colors::SettingsColors;
use super::project_pages::write_project;
use super::window::SettingsView;
use crate::components::screen_reader::announcement;
use crate::components::scroll_bar::{Scrollable, scroll_bar};
use crate::components::tooltip::WithTooltip;
use crate::project_glyphs::{OFFERED_GLYPHS, PROJECT_GLYPH_GROUPS, ProjectGlyph};
use crate::shared_settings::settings_in_file;
use crate::spoken;
use crate::words::t;

pub(super) const PALETTE_WIDTH: f32 = 302.0;
const PALETTE_HEIGHT: f32 = 360.0;
const CELL_GLYPH_SIDE: f32 = 16.0;
const CELL_RADIUS: f32 = 5.0;
const HIGHLIGHT_RING: f32 = 2.0;
const HEADER_TEXT_SIZE: f32 = 10.0;
const GRID_BAR_GAP: f32 = 6.0;
const GROUP_BAR_HEIGHT: f32 = 31.0;
const GROUP_BAR_SIDE_INSET: f32 = 8.0;
const GROUP_BUTTON_HEIGHT: f32 = 20.0;
const GROUP_BUTTON_TOP_INSET: f32 = 4.0;
const GROUP_GLYPH_SIDE: f32 = 13.0;
const RULE_THICKNESS: f32 = 1.0;
const GRID_HEIGHT: f32 = PALETTE_HEIGHT - GRID_BAR_GAP - GROUP_BAR_HEIGHT;
const SCROLL_BAR: &str = "icon-palette-scroll-bar";

static LAYOUT: LazyLock<PaletteLayout> = LazyLock::new(|| {
    let sizes = PROJECT_GLYPH_GROUPS.iter().map(|it| it.glyphs.len());
    PaletteLayout::new(sizes, GRID_HEIGHT)
});

/// The palette while it is up, its cells named by their place among those offered.
pub(super) struct IconPalette {
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
    highlighted: usize,
    scroll: ScrollHandle,
}

impl IconPalette {
    fn scroll_to(&self, offset: f32) {
        self.scroll.set_offset(point(px(0.0), px(-offset)));
    }

    /// GPUI holds a wheel's offset within the ends only as it next lays out.
    fn scrolled(&self, cx: &Context<SettingsView>) -> f32 {
        let extent = self.scroll.extent(cx);
        extent.offset.clamp(0.0, LAYOUT.furthest_scroll())
    }

    fn walk(&mut self, step: Step) {
        self.highlighted = LAYOUT.destination(self.highlighted, step);
        self.scroll_to(LAYOUT.scroll_centring(self.highlighted));
    }
}

impl SettingsView {
    /// Opened on the glyph drawn now, with the keyboard.
    pub(super) fn toggle_icon_palette(
        &mut self,
        drawn: ProjectGlyph,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) {
        // The press goes on to the window's root, which would take the keyboard.
        window.prevent_default();
        if self.icon_palette.is_some() {
            self.close_icon_palette(window, cx);
            return;
        }
        let palette = IconPalette {
            focus: cx.focus_handle(),
            focus_before: window.focused(cx),
            highlighted: place_of(drawn),
            scroll: ScrollHandle::new(),
        };
        palette.scroll_to(LAYOUT.scroll_centring(palette.highlighted));
        window.focus(&palette.focus, cx);
        self.icon_palette = Some(palette);
        cx.notify();
    }

    /// The keyboard goes back where it was, unless the press that closed the
    /// palette took it elsewhere.
    pub(super) fn close_icon_palette(
        &mut self,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) {
        let Some(palette) = self.icon_palette.take() else {
            return;
        };
        if let Some(before) = palette.focus_before
            && palette.focus.is_focused(window)
        {
            window.focus(&before, cx);
        }
        cx.notify();
    }

    fn pick_glyph(
        &mut self,
        project: &ProjectId,
        place: usize,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) {
        if let Some(glyph) = OFFERED_GLYPHS.get(place) {
            let file = settings_in_file(project, cx).cloned();
            write_project(
                project,
                |settings| settings.pick_icon_glyph(Some(glyph.name), file.as_ref()),
                cx,
            );
        }
        self.close_icon_palette(window, cx);
    }

    fn palette_key_down(
        &mut self,
        project: &ProjectId,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<SettingsView>,
    ) {
        let Some(palette) = &mut self.icon_palette else {
            return;
        };
        if event.keystroke.modifiers.modified() {
            return;
        }
        match event.keystroke.key.as_str() {
            "left" => palette.walk(Step::Left),
            "right" => palette.walk(Step::Right),
            "up" => palette.walk(Step::Up),
            "down" => palette.walk(Step::Down),
            "enter" => {
                let highlighted = palette.highlighted;
                self.pick_glyph(project, highlighted, window, cx);
            }
            "escape" => self.close_icon_palette(window, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

fn place_of(glyph: ProjectGlyph) -> usize {
    let place = OFFERED_GLYPHS.iter().position(|it| *it == glyph);
    place.unwrap_or_default()
}

pub(super) fn icon_palette(
    palette: &IconPalette,
    project: &ProjectId,
    drawn: ProjectGlyph,
    colors: SettingsColors,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> AnyElement {
    let bar = scroll_bar(
        SCROLL_BAR,
        Axis::Vertical,
        palette.scroll.clone(),
        colors.secondary_text,
        window,
        cx,
    );
    let grid = div()
        .id("icon-palette-grid")
        .debug_selector(|| "icon-palette-grid".to_owned())
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&palette.scroll)
        .child(rows_in_view(palette, project, drawn, colors, window, cx));
    let project = project.clone();
    div()
        .id("icon-palette")
        .role(Role::Group)
        .aria_label(t!("project-icon-label"))
        .track_focus(&palette.focus)
        .on_key_down(cx.listener(move |view, event, window, cx| {
            view.palette_key_down(&project, event, window, cx);
        }))
        .w_full()
        .h(px(PALETTE_HEIGHT))
        .flex()
        .flex_col()
        .gap(px(GRID_BAR_GAP))
        .child(
            div()
                .relative()
                .flex_none()
                .h(px(GRID_HEIGHT))
                .child(grid)
                .child(bar),
        )
        .child(group_bar(colors, cx))
        .children(
            highlighted_name(palette, drawn, window)
                .map(|name| announcement("icon-palette-highlighted", name)),
        )
        .into_any_element()
}

/// The keyboard stays on the palette, so a screen reader is told the cell the
/// arrows reach.
fn highlighted_name(palette: &IconPalette, drawn: ProjectGlyph, window: &Window) -> Option<String> {
    let glyph = OFFERED_GLYPHS.get(palette.highlighted)?;
    palette
        .focus
        .is_focused(window)
        .then(|| spoken::selectable(glyph.name, *glyph == drawn))
}

/// As tall as every row, holding only those in view.
fn rows_in_view(
    palette: &IconPalette,
    project: &ProjectId,
    drawn: ProjectGlyph,
    colors: SettingsColors,
    window: &Window,
    cx: &Context<SettingsView>,
) -> AnyElement {
    let scrolled = palette.scrolled(cx);
    let has_keyboard = palette.focus.is_focused(window);
    let cells = LAYOUT.cells_in_view(scrolled).filter_map(|placed| {
        let glyph = *OFFERED_GLYPHS.get(placed.index)?;
        let is_highlighted = has_keyboard && palette.highlighted == placed.index;
        let project = project.clone();
        Some(
            cell(glyph, glyph == drawn, is_highlighted, colors)
                .absolute()
                .left(px(placed.left))
                .top(px(placed.top))
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.pick_glyph(&project, placed.index, window, cx);
                })),
        )
    });
    let headers = LAYOUT.headers_in_view(scrolled).filter_map(|placed| {
        let group = PROJECT_GLYPH_GROUPS.get(placed.group)?;
        Some(
            div()
                .debug_selector(move || format!("icon-palette-header-{}", placed.group))
                .absolute()
                .left_0()
                .top(px(placed.top))
                .w_full()
                .h(px(HEADER_HEIGHT))
                .flex()
                .items_center()
                .bg(colors.popover().background)
                .text_size(px(HEADER_TEXT_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.secondary_text)
                .child((group.title)()),
        )
    });
    div()
        .relative()
        .mx_auto()
        .w(px(CONTENT_WIDTH))
        .h(px(LAYOUT.height()))
        .children(cells)
        .children(headers)
        .into_any_element()
}

/// Filled where it is the project's icon, ringed where the arrows are.
fn cell(
    glyph: ProjectGlyph,
    is_drawn: bool,
    is_highlighted: bool,
    colors: SettingsColors,
) -> Stateful<gpui::Div> {
    let name = glyph.name;
    let color = if is_drawn { gpui::white() } else { colors.text };
    div()
        .id(name)
        .debug_selector(move || format!("icon-palette-{name}"))
        .role(Role::Button)
        .aria_label(spoken::selectable(name, is_drawn))
        .with_tooltip(name)
        .flex()
        .items_center()
        .justify_center()
        .size(px(CELL_SIDE))
        .rounded(px(CELL_RADIUS))
        .when(is_drawn, |cell| cell.bg(colors.accent))
        .when(is_highlighted, |cell| {
            cell.border(px(HIGHLIGHT_RING)).border_color(colors.accent)
        })
        .child(
            svg()
                .flex_none()
                .path(glyph.path)
                .size(px(CELL_GLYPH_SIDE))
                .text_color(color),
        )
}

/// A button per group, its first glyph standing for it.
fn group_bar(colors: SettingsColors, cx: &Context<SettingsView>) -> AnyElement {
    let buttons = PROJECT_GLYPH_GROUPS
        .iter()
        .enumerate()
        .map(|(index, group)| {
            let title = (group.title)();
            div()
                .id(("icon-palette-group", index))
                .debug_selector(move || format!("icon-palette-group-{index}"))
                .role(Role::Button)
                .aria_label(title.clone())
                .with_tooltip(title)
                .flex_1()
                .h(px(GROUP_BUTTON_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .children(group.glyphs.first().map(|glyph| {
                    svg()
                        .path(glyph.path)
                        .size(px(GROUP_GLYPH_SIDE))
                        .text_color(colors.secondary_text)
                }))
                .on_click(cx.listener(move |view, _, _, cx| {
                    if let Some(palette) = &view.icon_palette {
                        palette.scroll_to(LAYOUT.scroll_to_group(index));
                        cx.notify();
                    }
                }))
        });
    div()
        .flex_none()
        .h(px(GROUP_BAR_HEIGHT))
        .border_t(px(RULE_THICKNESS))
        .border_color(colors.rule)
        .pt(px(GROUP_BUTTON_TOP_INSET))
        .px(px(GROUP_BAR_SIDE_INSET))
        .flex()
        .flex_row()
        .children(buttons)
        .into_any_element()
}
