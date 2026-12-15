//! A settings page's layout: titled cards of rows down the page, each row's
//! label on the left and its control on the right, a caption under a row.

use gpui::{AnyElement, Div, FontWeight, SharedString, div, prelude::*, px};

use super::colors::SettingsColors;
use super::controls::info_button;
use crate::metrics::HAIRLINE_THICKNESS;

pub(crate) const PAGE_TOP_INSET: f32 = 18.0;
pub(crate) const PAGE_SIDE_INSET: f32 = 20.0;
pub(crate) const PAGE_BOTTOM_INSET: f32 = 26.0;
const GROUP_SPACING: f32 = 14.0;
pub(crate) const CONTROL_TEXT_SIZE: f32 = 12.0;
pub(crate) const SMALL_TEXT_SIZE: f32 = 11.0;
pub(crate) const ROW_TEXT_SIZE: f32 = 13.0;
const GROUP_TITLE_INSET: f32 = 10.0;
const GROUP_TITLE_GAP: f32 = 6.0;
pub(crate) const CARD_RADIUS: f32 = 10.0;
pub(crate) const RULE_THICKNESS: f32 = 1.0;
pub(crate) const ROW_SIDE_INSET: f32 = 12.0;
pub(crate) const ROW_VERTICAL_INSET: f32 = 6.0;
const ROW_MIN_HEIGHT: f32 = 36.0;
pub(crate) const ROW_SPACING: f32 = 12.0;
pub(crate) const CONTROL_SPACING: f32 = 8.0;
const CONTROL_MAX_WIDTH: f32 = 260.0;
const CAPTION_BOTTOM_INSET: f32 = 8.0;
const LABEL_INFO_GAP: f32 = 4.0;

/// A card's entry: a ruled row, or a caption tucked under the row before it.
pub(crate) enum FormRow {
    Row(AnyElement),
    Caption(SharedString),
}

/// The page's groups down a column on the page colour.
pub(crate) fn form(groups: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(GROUP_SPACING))
        .pt(px(PAGE_TOP_INSET))
        .px(px(PAGE_SIDE_INSET))
        .pb(px(PAGE_BOTTOM_INSET))
        .children(groups)
}

/// The white card and hairline a group of rows and the scope card share.
pub(crate) fn card_face(radius: f32, colors: SettingsColors) -> Div {
    div()
        .bg(colors.card)
        .rounded(px(radius))
        .border(px(HAIRLINE_THICKNESS))
        .border_color(colors.rule)
}

/// A titled card of rows, ruled between them. A caption opening the card is a row itself.
pub(crate) fn group(
    title: Option<SharedString>,
    rows: Vec<FormRow>,
    colors: SettingsColors,
) -> AnyElement {
    group_under(title.map(IntoElement::into_any_element), rows, colors)
}

/// A card under a title with its help behind an (i).
pub(crate) fn group_with_info(
    id: &'static str,
    title: SharedString,
    info: SharedString,
    rows: Vec<FormRow>,
    colors: SettingsColors,
) -> AnyElement {
    let title = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(LABEL_INFO_GAP))
        .child(title)
        .child(info_button(id, info, colors));
    group_under(Some(title.into_any_element()), rows, colors)
}

fn group_under(
    title: Option<AnyElement>,
    rows: Vec<FormRow>,
    colors: SettingsColors,
) -> AnyElement {
    let mut entries: Vec<AnyElement> = Vec::new();
    for (index, row) in rows.into_iter().enumerate() {
        let (content, is_caption) = match row {
            FormRow::Row(element) => (element, false),
            FormRow::Caption(text) if index > 0 => (caption(text, colors), true),
            FormRow::Caption(text) => (caption(text, colors), false),
        };
        if index > 0 && !is_caption {
            entries.push(
                div()
                    .mx(px(ROW_SIDE_INSET))
                    .h(px(RULE_THICKNESS))
                    .bg(colors.rule)
                    .into_any_element(),
            );
        }
        entries.push(
            div()
                .flex()
                .flex_col()
                .justify_center()
                .px(px(ROW_SIDE_INSET))
                .when(!is_caption, |row| {
                    row.py(px(ROW_VERTICAL_INSET)).min_h(px(ROW_MIN_HEIGHT))
                })
                .when(is_caption, |row| row.pb(px(CAPTION_BOTTOM_INSET)))
                .child(content)
                .into_any_element(),
        );
    }
    div()
        .flex()
        .flex_col()
        .when_some(title, |group, title| {
            group.child(
                div()
                    .px(px(GROUP_TITLE_INSET))
                    .pb(px(GROUP_TITLE_GAP))
                    .text_size(px(SMALL_TEXT_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.secondary_text)
                    .child(title),
            )
        })
        .child(
            card_face(CARD_RADIUS, colors)
                .flex()
                .flex_col()
                .children(entries),
        )
        .into_any_element()
}

/// A value computed from the settings and shown live, such as a resolved path.
pub(crate) fn caption(text: SharedString, colors: SettingsColors) -> AnyElement {
    div()
        .text_size(px(SMALL_TEXT_SIZE))
        .text_color(colors.secondary_text)
        .child(text)
        .into_any_element()
}

/// The label, its (i) where it has help, then the controls at the right,
/// no wider than a field the mockup drew.
pub(crate) fn labeled(
    id: &'static str,
    label: impl Into<SharedString>,
    info: Option<SharedString>,
    controls: Vec<AnyElement>,
    colors: SettingsColors,
) -> FormRow {
    FormRow::Row(
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(ROW_SPACING))
            .child(label_with_info(id, label.into(), info, colors))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(CONTROL_SPACING))
                    .max_w(px(CONTROL_MAX_WIDTH))
                    .flex_1()
                    .children(controls),
            )
            .into_any_element(),
    )
}

pub(crate) fn label_with_info(
    id: &'static str,
    label: SharedString,
    info: Option<SharedString>,
    colors: SettingsColors,
) -> AnyElement {
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(LABEL_INFO_GAP))
        .text_size(px(ROW_TEXT_SIZE))
        .text_color(colors.text)
        .whitespace_nowrap()
        .child(label)
        .children(info.map(|info| info_button(id, info, colors)))
        .into_any_element()
}

const COLUMN_SPACING: f32 = 12.0;
const GLOBAL_COLUMN_WIDTH: f32 = 140.0;
const OVERRIDE_COLUMN_WIDTH: f32 = 210.0;
const OVERRIDE_CELL_SPACING: f32 = 6.0;

/// A project's setting beside the global it overrides, or a command beside its
/// default keys, at widths every row and its card's heading share.
pub(crate) fn override_columns(
    setting: AnyElement,
    global: AnyElement,
    own: Vec<AnyElement>,
) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(COLUMN_SPACING))
        .child(div().flex_1().min_w_0().child(setting))
        .child(
            div()
                .flex_none()
                .w(px(GLOBAL_COLUMN_WIDTH))
                .min_w_0()
                .overflow_hidden()
                .child(global),
        )
        .child(
            div()
                .flex_none()
                .w(px(OVERRIDE_COLUMN_WIDTH))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(OVERRIDE_CELL_SPACING))
                .children(own),
        )
        .into_any_element()
}

/// The heading row naming a table's columns.
pub(crate) fn column_headings(
    title: SharedString,
    global: SharedString,
    own: SharedString,
    colors: SettingsColors,
) -> FormRow {
    let heading = |text: SharedString| {
        div()
            .text_size(px(SMALL_TEXT_SIZE))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.secondary_text)
            .child(text)
            .into_any_element()
    };
    FormRow::Row(override_columns(
        heading(title),
        heading(global),
        vec![heading(own)],
    ))
}

/// A table row's setting name, bold where the row holds a change of its own.
pub(crate) fn setting_name(
    text: impl Into<SharedString>,
    is_changed: bool,
    colors: SettingsColors,
) -> AnyElement {
    div()
        .text_size(px(ROW_TEXT_SIZE))
        .text_color(colors.text)
        .when(is_changed, |name| name.font_weight(FontWeight::SEMIBOLD))
        .child(text.into())
        .into_any_element()
}

/// What a table row's global column says, in the secondary colour.
pub(crate) fn global_value(text: impl Into<SharedString>, colors: SettingsColors) -> AnyElement {
    div()
        .truncate()
        .text_size(px(CONTROL_TEXT_SIZE))
        .text_color(colors.secondary_text)
        .child(text.into())
        .into_any_element()
}
