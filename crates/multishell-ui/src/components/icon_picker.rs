//! The grid of glyphs an icon is picked from, for a bubble under its field:
//! groups under pinned headers, a bar that jumps to one, and the arrows.

mod layout;

use std::sync::LazyLock;

use gpui::{
    AnyElement, App, Axis, Context, Entity, EventEmitter, FocusHandle, FontWeight, Hsla,
    KeyDownEvent, Role, ScrollHandle, Stateful, Window, div, point, prelude::*, px, svg,
};

use self::layout::{CELL_SIDE, CONTENT_WIDTH, HEADER_HEIGHT, PickerLayout, Step};
use super::screen_reader::announcement;
use super::scroll_bar::{Scrollable, scroll_bar};
use super::text_field::{FocusNextField, FocusPreviousField};
use super::tooltip::WithTooltip;
use crate::picker_glyphs::{OFFERED_GLYPHS, PICKER_GLYPH_GROUPS, PickerGlyph, PickerGroupName};

pub const ICON_PICKER_WIDTH: f32 = 302.0;
const PICKER_HEIGHT: f32 = 360.0;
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
const GRID_HEIGHT: f32 = PICKER_HEIGHT - GRID_BAR_GAP - GROUP_BAR_HEIGHT;
const SCROLL_BAR: &str = "icon-picker-scroll-bar";

static LAYOUT: LazyLock<PickerLayout> = LazyLock::new(|| {
    let sizes = PICKER_GLYPH_GROUPS.iter().map(|it| it.glyphs.len());
    PickerLayout::new(sizes, GRID_HEIGHT)
});

#[derive(Clone, Copy, Debug)]
pub struct IconPickerColors {
    pub text: Hsla,
    pub secondary_text: Hsla,
    pub accent: Hsla,
    pub rule: Hsla,
    /// Opaque, as the cells scroll under a header.
    pub header_background: Hsla,
}

pub struct IconPickerParts {
    /// The glyph the icon is now.
    pub drawn: PickerGlyph,
    pub label: String,
    /// What a screen reader says for `drawn`: its name, and that it is selected.
    pub spoken_drawn: String,
    pub group_title: fn(PickerGroupName) -> String,
    pub colors: IconPickerColors,
}

impl IconPickerParts {
    fn spoken(&self, glyph: PickerGlyph) -> String {
        if glyph == self.drawn {
            self.spoken_drawn.clone()
        } else {
            glyph.name.to_owned()
        }
    }
}

/// Its owner takes it down on either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconPickerEvent {
    Picked(PickerGlyph),
    Dismissed,
}

/// The picker while it is up, its cells named by their place among those offered.
pub struct IconPicker {
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
    highlighted: usize,
    scroll: ScrollHandle,
}

impl EventEmitter<IconPickerEvent> for IconPicker {}

impl IconPicker {
    /// Opened on the glyph drawn now, with the keyboard.
    pub fn new(
        drawn: PickerGlyph,
        window: &mut Window,
        cx: &mut Context<IconPicker>,
    ) -> IconPicker {
        let picker = IconPicker {
            focus: cx.focus_handle(),
            focus_before: window.focused(cx),
            highlighted: place_of(drawn),
            scroll: ScrollHandle::new(),
        };
        picker.scroll_to(LAYOUT.scroll_centring(picker.highlighted));
        window.focus(&picker.focus, cx);
        picker
    }

    /// The keyboard goes back where it was, unless the press that closed the
    /// picker took it elsewhere.
    pub fn give_keyboard_back(&self, window: &mut Window, cx: &mut App) {
        if let Some(before) = &self.focus_before
            && self.focus.is_focused(window)
        {
            window.focus(before, cx);
        }
    }

    fn scroll_to(&self, offset: f32) {
        self.scroll.set_offset(point(px(0.0), px(-offset)));
    }

    /// GPUI holds a wheel's offset within the ends only as it next lays out.
    fn scrolled(&self, cx: &App) -> f32 {
        let extent = self.scroll.extent(cx);
        extent.offset.clamp(0.0, LAYOUT.furthest_scroll())
    }

    fn walk(&mut self, step: Step) {
        self.highlighted = LAYOUT.destination(self.highlighted, step);
        self.scroll_to(LAYOUT.scroll_centring(self.highlighted));
    }

    fn pick(&self, place: usize, cx: &mut Context<IconPicker>) {
        cx.emit(match OFFERED_GLYPHS.get(place) {
            Some(glyph) => IconPickerEvent::Picked(*glyph),
            None => IconPickerEvent::Dismissed,
        });
    }

    fn key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<IconPicker>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        match event.keystroke.key.as_str() {
            "left" => self.walk(Step::Left),
            "right" => self.walk(Step::Right),
            "up" => self.walk(Step::Up),
            "down" => self.walk(Step::Down),
            "enter" => self.pick(self.highlighted, cx),
            "escape" => cx.emit(IconPickerEvent::Dismissed),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

fn place_of(glyph: PickerGlyph) -> usize {
    let place = OFFERED_GLYPHS.iter().position(|it| *it == glyph);
    place.unwrap_or_default()
}

pub fn icon_picker(
    picker: &Entity<IconPicker>,
    parts: IconPickerParts,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let bar = scroll_bar(
        SCROLL_BAR,
        Axis::Vertical,
        picker.read(cx).scroll.clone(),
        parts.colors.secondary_text,
        window,
        cx,
    );
    let state = picker.read(cx);
    let grid = div()
        .id("icon-picker-grid")
        .debug_selector(|| "icon-picker-grid".to_owned())
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&state.scroll)
        .child(rows_in_view(picker, &parts, window, cx));
    div()
        .id("icon-picker")
        .role(Role::Group)
        .aria_label(parts.label.clone())
        .track_focus(&state.focus)
        // Tab keeps the keyboard here, as in a popover's window of its own.
        .on_action(|_: &FocusNextField, _, _| {})
        .on_action(|_: &FocusPreviousField, _, _| {})
        .on_key_down(window.listener_for(picker, |picker, event, _, cx| {
            picker.key_down(event, cx);
        }))
        .w_full()
        .h(px(PICKER_HEIGHT))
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
        .child(group_bar(picker, &parts, window))
        .children(
            highlighted_name(state, &parts, window)
                .map(|name| announcement("icon-picker-highlighted", name)),
        )
        .into_any_element()
}

/// The keyboard stays on the picker, so a screen reader is told the cell the
/// arrows reach.
fn highlighted_name(
    picker: &IconPicker,
    parts: &IconPickerParts,
    window: &Window,
) -> Option<String> {
    let glyph = OFFERED_GLYPHS.get(picker.highlighted)?;
    picker
        .focus
        .is_focused(window)
        .then(|| parts.spoken(*glyph))
}

/// As tall as every row, holding only those in view.
fn rows_in_view(
    picker: &Entity<IconPicker>,
    parts: &IconPickerParts,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let state = picker.read(cx);
    let scrolled = state.scrolled(cx);
    let has_keyboard = state.focus.is_focused(window);
    let cells = LAYOUT.cells_in_view(scrolled).filter_map(|placed| {
        let glyph = *OFFERED_GLYPHS.get(placed.index)?;
        let is_highlighted = has_keyboard && state.highlighted == placed.index;
        Some(
            cell(glyph, parts, is_highlighted)
                .absolute()
                .left(px(placed.left))
                .top(px(placed.top))
                .on_click(window.listener_for(picker, move |picker, _, _, cx| {
                    picker.pick(placed.index, cx);
                })),
        )
    });
    let headers = LAYOUT.headers_in_view(scrolled).filter_map(|placed| {
        let group = PICKER_GLYPH_GROUPS.get(placed.group)?;
        Some(
            div()
                .debug_selector(move || format!("icon-picker-header-{}", placed.group))
                .absolute()
                .left_0()
                .top(px(placed.top))
                .w_full()
                .h(px(HEADER_HEIGHT))
                .flex()
                .items_center()
                .bg(parts.colors.header_background)
                .text_size(px(HEADER_TEXT_SIZE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(parts.colors.secondary_text)
                .child((parts.group_title)(group.name)),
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

/// Filled where it is the icon now, ringed where the arrows are.
fn cell(glyph: PickerGlyph, parts: &IconPickerParts, is_highlighted: bool) -> Stateful<gpui::Div> {
    let (name, colors) = (glyph.name, parts.colors);
    let is_drawn = glyph == parts.drawn;
    let color = if is_drawn { gpui::white() } else { colors.text };
    div()
        .id(name)
        .debug_selector(move || format!("icon-picker-{name}"))
        .role(Role::Button)
        .aria_label(parts.spoken(glyph))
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
fn group_bar(picker: &Entity<IconPicker>, parts: &IconPickerParts, window: &Window) -> AnyElement {
    let colors = parts.colors;
    let buttons = PICKER_GLYPH_GROUPS
        .iter()
        .enumerate()
        .map(|(index, group)| {
            let title = (parts.group_title)(group.name);
            div()
                .id(("icon-picker-group", index))
                .debug_selector(move || format!("icon-picker-group-{index}"))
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
                .on_click(window.listener_for(picker, move |picker, _, _, cx| {
                    picker.scroll_to(LAYOUT.scroll_to_group(index));
                    cx.notify();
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

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, Subscription, TestAppContext, VisualTestContext, hsla};

    use super::*;
    use crate::appearance::set_default_appearance_for_test;
    use crate::nodes_for_test::SpokenNodes;
    use crate::picker_glyphs::picker_glyph;

    struct PickerOwner {
        picker: Entity<IconPicker>,
        said: Vec<IconPickerEvent>,
        _events: Subscription,
    }

    impl Render for PickerOwner {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let grey = hsla(0.0, 0.0, 0.5, 1.0);
            let parts = IconPickerParts {
                drawn: picker_glyph(Some("hammer")),
                label: "Icon".to_owned(),
                spoken_drawn: "hammer, selected".to_owned(),
                group_title: |group| format!("{group:?}"),
                colors: IconPickerColors {
                    text: grey,
                    secondary_text: grey,
                    accent: grey,
                    rule: grey,
                    header_background: grey,
                },
            };
            let picker = icon_picker(&self.picker, parts, window, cx);
            div().w(px(ICON_PICKER_WIDTH)).child(picker)
        }
    }

    fn picker_on_the_hammer(
        cx: &mut TestAppContext,
    ) -> (Entity<PickerOwner>, &mut VisualTestContext) {
        cx.update(|cx| {
            set_default_appearance_for_test(cx);
        });
        let (owner, cx) = cx.add_window_view(|window, cx| {
            let hammer = picker_glyph(Some("hammer"));
            let picker = cx.new(|cx| IconPicker::new(hammer, window, cx));
            let events = cx.subscribe(&picker, |owner: &mut PickerOwner, _, event, _| {
                owner.said.push(*event);
            });
            PickerOwner {
                picker,
                said: Vec::new(),
                _events: events,
            }
        });
        cx.run_until_parked();
        (owner, cx)
    }

    #[test]
    fn a_screen_reader_is_told_the_glyph_the_arrows_reach_and_which_one_is_selected() {
        let mut cx = TestAppContext::single();
        let (_owner, cx) = picker_on_the_hammer(&mut cx);
        let announced = |cx: &mut VisualTestContext| {
            let nodes = SpokenNodes::of(cx);
            nodes
                .values("Label")
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };

        assert_eq!(announced(cx), ["hammer, selected"]);
        cx.simulate_keystrokes("right");
        assert_eq!(announced(cx), ["hammer.fill"]);
        cx.simulate_keystrokes("left");
        assert_eq!(announced(cx), ["hammer, selected"]);
    }

    #[test]
    fn return_and_a_click_say_what_was_picked_and_escape_that_nothing_was() {
        let mut cx = TestAppContext::single();
        let (owner, cx) = picker_on_the_hammer(&mut cx);

        cx.simulate_keystrokes("right enter escape");
        let hammer = cx.debug_bounds("icon-picker-hammer").unwrap();
        cx.simulate_click(hammer.center(), Modifiers::none());

        let picked = |name| IconPickerEvent::Picked(picker_glyph(Some(name)));
        assert_eq!(
            owner.read_with(cx, |owner, _| owner.said.clone()),
            [
                picked("hammer.fill"),
                IconPickerEvent::Dismissed,
                picked("hammer")
            ]
        );
    }
}
