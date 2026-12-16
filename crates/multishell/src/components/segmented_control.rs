//! A row of joined buttons, one of them chosen, as a two-way mode switch, and
//! the well they stand in, which a bar's step arrows share.

use gpui::{Div, FontWeight, Hsla, Role, SharedString, Stateful, Toggled, div, prelude::*, px};

use super::ClickHandler;
use super::screen_reader::DisabledControl;
use crate::text_width::{TextFace, TextWidth};
use crate::theme::{InterfaceColorKey, InterfaceSection, Theme};

pub(crate) const SEGMENT_HEIGHT: f32 = 18.0;
pub(crate) const SEGMENT_CORNER_RADIUS: f32 = 4.0;
const SEGMENT_SIDE_PADDING: f32 = 8.0;
const WELL_CORNER_RADIUS: f32 = 6.0;
const WELL_INSET: f32 = 2.0;
const SEGMENT_GAP: f32 = 2.0;
/// AppKit's own, over the tertiary text a disabled control takes already.
pub(crate) const DISABLED_OPACITY: f32 = 0.5;

#[derive(Clone, Copy, Debug)]
pub(crate) struct SegmentedControlColors {
    pub(crate) fill: Hsla,
    pub(crate) chosen_background: Hsla,
    pub(crate) text: Hsla,
    pub(crate) chosen_text: Hsla,
}

impl SegmentedControlColors {
    pub(crate) fn of(theme: &Theme, section: InterfaceSection) -> SegmentedControlColors {
        let color = |key| theme.interface_color(key, section);
        SegmentedControlColors {
            fill: color(InterfaceColorKey::Fill),
            chosen_background: color(InterfaceColorKey::SelectionBackground),
            text: color(InterfaceColorKey::TextSecondary),
            chosen_text: color(InterfaceColorKey::Text),
        }
    }

    pub(crate) fn disabled(theme: &Theme, section: InterfaceSection) -> SegmentedControlColors {
        let enabled = SegmentedControlColors::of(theme, section);
        let faded = |color: Hsla| color.opacity(DISABLED_OPACITY);
        let text = faded(theme.interface_color(InterfaceColorKey::TextTertiary, section));
        SegmentedControlColors {
            fill: enabled.fill,
            chosen_background: faded(enabled.chosen_background),
            text,
            chosen_text: text,
        }
    }
}

pub(crate) struct Segment {
    pub(crate) label: SharedString,
    pub(crate) is_chosen: bool,
    pub(crate) on_click: ClickHandler,
}

impl Segment {
    fn font_weight(&self) -> FontWeight {
        if self.is_chosen {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        }
    }
}

/// Empty; the caller adds its segments.
pub(crate) fn segment_well(fill: Hsla) -> Div {
    div()
        .flex()
        .flex_row()
        .p(px(WELL_INSET))
        .gap(px(SEGMENT_GAP))
        .rounded(px(WELL_CORNER_RADIUS))
        .bg(fill)
}

pub(crate) fn segment_well_width(segment_widths: &[f32]) -> f32 {
    let gaps = SEGMENT_GAP * segment_widths.len().saturating_sub(1) as f32;
    segment_widths.iter().sum::<f32>() + gaps + 2.0 * WELL_INSET
}

/// What `segmented_control` draws `segments` across where they hug their words.
pub(crate) fn segmented_control_width(
    segments: &[Segment],
    text_size: f32,
    width_of: TextWidth,
) -> f32 {
    let widths: Vec<f32> = segments
        .iter()
        .map(|segment| {
            let face = TextFace::Interface(segment.font_weight());
            width_of(&segment.label, face, text_size).ceil() + 2.0 * SEGMENT_SIDE_PADDING
        })
        .collect();
    segment_well_width(&widths)
}

/// Each segment as wide as its words, or an equal share of the row where the
/// control `fills_width`.
pub(crate) fn segmented_control(
    id: &'static str,
    segments: Vec<Segment>,
    text_size: f32,
    colors: SegmentedControlColors,
    fills_width: bool,
) -> Div {
    let buttons = segments.into_iter().enumerate().map(|(index, segment)| {
        let button = segment_button(id, index, &segment, colors);
        let on_click = segment.on_click;
        button
            .map(|button| match fills_width {
                true => button.flex_1(),
                false => button.flex_none(),
            })
            .on_click(move |event, window, cx| on_click(event, window, cx))
    });
    segments_well(text_size, colors).children(buttons)
}

/// As wide as `segmented_control` draws the same segments, and taking no press.
pub(crate) fn disabled_segmented_control(
    id: &'static str,
    segments: Vec<Segment>,
    text_size: f32,
    colors: SegmentedControlColors,
) -> Div {
    let buttons = segments.into_iter().enumerate().map(|(index, segment)| {
        segment_button(id, index, &segment, colors)
            .flex_none()
            .reads_as_disabled()
    });
    segments_well(text_size, colors).children(buttons)
}

fn segments_well(text_size: f32, colors: SegmentedControlColors) -> Div {
    segment_well(colors.fill)
        .whitespace_nowrap()
        .text_size(px(text_size))
}

fn segment_button(
    id: &'static str,
    index: usize,
    segment: &Segment,
    colors: SegmentedControlColors,
) -> Stateful<Div> {
    let selector = format!("segment {}", segment.label);
    div()
        .id((id, index))
        .debug_selector(move || selector)
        .role(Role::RadioButton)
        .aria_label(segment.label.clone())
        .aria_toggled(Toggled::from(segment.is_chosen))
        .flex()
        .items_center()
        .justify_center()
        .h(px(SEGMENT_HEIGHT))
        .px(px(SEGMENT_SIDE_PADDING))
        .rounded(px(SEGMENT_CORNER_RADIUS))
        .font_weight(segment.font_weight())
        .map(|button| match segment.is_chosen {
            true => button
                .bg(colors.chosen_background)
                .text_color(colors.chosen_text),
            false => button.text_color(colors.text),
        })
        .child(segment.label.clone())
}
